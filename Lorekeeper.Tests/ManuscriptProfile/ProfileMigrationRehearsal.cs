using System.Text.Json;
using Lorekeeper.Authoring;
using Lorekeeper.Citations;
using Lorekeeper.Context;
using Lorekeeper.EditorChat;
using Lorekeeper.ImportExport;
using Lorekeeper.Manuscripts;
using Lorekeeper.Manuscripts.Import;
using Lorekeeper.Models;
using Lorekeeper.Persistence;
using Lorekeeper.ProjectArchive;
using Lorekeeper.Publish;
using Lorekeeper.Tests.ManuscriptProfile;
using Lorekeeper.VersionHistory.Snapshots;
using Microsoft.Data.Sqlite;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Logging.Abstractions;

namespace Lorekeeper.Tests;

// Reuse the archive integration fixture. Only disposable projects pass through the prototype.
public sealed partial class ProjectImportJobIntegrationTests
{
    [Theory]
    [InlineData("At sea. We saw ", ManuscriptAnnotationAnchorState.Current)]
    [InlineData("At sea.\n\n \t\nWe saw ", ManuscriptAnnotationAnchorState.Current)]
    [InlineData("We finally saw ", ManuscriptAnnotationAnchorState.Outdated)]
    public async Task ProfileRehearsalPreservesHistoryAnchorsAssetsAndRetriedWrites(
        string prefix, ManuscriptAnnotationAnchorState expectedState)
    {
        await using var connection = new SqliteConnection("Data Source=:memory:");
        await connection.OpenAsync();
        var options = new DbContextOptionsBuilder<AppDbContext>().UseSqlite(connection)
            .UseQueryTrackingBehavior(QueryTrackingBehavior.NoTracking).Options;
        await using var db = new AppDbContext(options, NullLogger<AppDbContext>.Instance);
        await db.Database.MigrateAsync();
        var database = Database(db);
        var source = new Project { Name = "Atlas", Slug = "atlas" };
        var destination = new Project { Name = "Imported", Slug = "imported" };
        var chapter = new Chapter { Project = source, Title = "Crossing", ManuscriptRevision = 3 };
        var picture = new PublishAsset
        {
            ProjectId = source.Id, FileName = "shore.png", ContentType = "image/png",
            Data = TinyPng(), Source = PublishAssetSource.Uploaded,
        };
        var style = new ManuscriptStyleView(Guid.NewGuid(), "Journal", ManuscriptStyleKind.Paragraph,
            "journal", new(FontSizePoints: 11.5, Italic: true), 2);
        var doc = new ManuscriptDocument
        {
            ManuscriptId = chapter.Id, Revision = chapter.ManuscriptRevision,
            Content =
            [
                new()
                {
                    Id = "bN4w8Tz3H6q", StyleRole = style.SemanticRole,
                    ParagraphPresentation = new() { Italic = false },
                    Content = [new() { Text = "We saw " }, new() { Text = "shore", Marks = [new() { Type = ManuscriptMarkType.Strong }] }],
                },
                new()
                {
                    Id = Guid.NewGuid().ToString("N"), Type = ManuscriptBlockType.Figure,
                    StyleRole = "figure-caption", ImageId = picture.Id, AltText = "Coast",
                    FigurePresentation = new() { WidthPercent = 70 }, Content = [new() { Text = "Landfall" }],
                },
            ],
        };
        var textId = doc.Content[0].Id;
        chapter.ManuscriptJson = ManuscriptCodec.Serialize(doc);
        var edition = new PublicationEdition { Project = source, Name = "Travel", Format = PublicationEditionFormat.Epub };
        var section = new PublicationSection { Project = source, Title = "Colophon", Revision = 1 };
        section.ManuscriptJson = ManuscriptCodec.Serialize(ManuscriptCodec.FromPlainText(section.Id, "Colophon."));
        var page = new DesignedPage { Project = source, Name = "Inset" };
        var content = new DesignedPageContent { Project = source, Page = page, Revision = 1 };
        content.SemanticManuscriptJson = ManuscriptCodec.Serialize(ManuscriptCodec.FromPlainText(content.Id, "The bay."));
        var book = new PublicationBook { Project = source };
        book.OutlineItems.Add(new()
        {
            TargetKind = PublishOutlineTargetKind.Chapter, TargetId = chapter.Id, ChapterId = chapter.Id,
        });
        db.AddRange(source, destination, chapter, picture, book, edition, section, page, content,
            new PublicationEditionChapterOverride
            {
                Chapter = chapter, Edition = edition, Revision = 4, BaseCoreRevision = doc.Revision,
                BaseCoreHash = ManuscriptCodec.HashPlainText(ManuscriptCodec.ProjectPlainText(doc)),
                ManuscriptJson = ManuscriptCodec.Serialize(doc with { Revision = 4 }),
            },
            new ManuscriptStyleDefinition
            {
                Project = source, Id = style.Id, Name = style.Name, NameKey = "JOURNAL", Kind = style.Kind,
                SemanticRole = style.SemanticRole, SemanticRoleKey = "JOURNAL", Revision = style.Revision,
                DefinitionJson = JsonSerializer.Serialize(style.Definition, ManuscriptCodec.JsonOptions),
            },
            new ManuscriptAnnotation
            {
                Chapter = chapter, Project = source, Kind = ManuscriptAnnotationKind.Note, Revision = 1,
                StartBlockId = textId, EndBlockId = textId, StartOffset = 7, EndOffset = 12,
                OriginalQuote = "shore", ContextBefore = "We saw ", NoteText = "Check landmark",
                AnchorManuscriptRevision = doc.Revision,
            });
        await db.SaveChangesAsync();
        db.ChangeTracker.Clear();

        var export = new ProjectImportExportService(database, new ProjectImportJobQueue(), new ProjectImportJobNotifier());
        var snapshots = new VersionHistorySnapshotWriter(export, database);
        var repo = Guid.NewGuid();
        var directory = Directory.CreateTempSubdirectory("Lorekeeper-Profile-");
        try
        {
            var before = await snapshots.WriteAsync(repo, source.Id, directory.FullName);
            var reader = new VersionHistorySnapshotReader();
            var saved = reader.Read(directory.FullName, repo, source.Id).Payload;
            var styles = saved.Manuscript.Styles.Select(s => new ManuscriptStyleView(
                s.Id, s.Name, s.Kind, s.SemanticRole, s.Definition, s.Revision)).ToArray();
            Assert.Equal(style, Assert.Single(styles));
            var core = Assert.Single(saved.Narrative.Chapters);
            var restored = VerifyProfile(core.ManuscriptJson, core.Id, core.ManuscriptRevision, styles);
            Assert.Equal(chapter.ManuscriptJson, ManuscriptCodec.Serialize(restored));
            var custom = Assert.Single(Assert.Single(saved.Publication.PublicationEditions).ChapterOverrides);
            var release = VerifyProfile(custom.ManuscriptJson, chapter.Id, custom.Revision, styles);
            var matter = Assert.Single(saved.Publication.PublicationSections);
            VerifyProfile(matter.ManuscriptJson, matter.Id, matter.Revision, styles);
            var inset = Assert.Single(Assert.Single(saved.Composition.DesignedPages).Contents);
            VerifyProfile(inset.SemanticManuscriptJson, inset.Id, inset.Revision, styles);
            Assert.Equal(picture.Data, saved.ImageData[restored.Content[1].ImageId!.Value]);
            Assert.Equal("shore", Assert.Single(saved.Narrative.Annotations).OriginalQuote);

            await RehearseProfileSaveAsync(database, db, source.Id, restored, styles, prefix, expectedState);
            var unchanged = reader.Read(directory.FullName, repo, source.Id);
            Assert.Equal(before.Manifest.ContentHash, unchanged.Manifest.ContentHash);
            Assert.Equal(core.ManuscriptJson, Assert.Single(unchanged.Payload.Narrative.Chapters).ManuscriptJson);
            var customState = await AuthoringPersistence.ReadTargetAsync(db, source.Id,
                $"release:{edition.Id}:chapter:{chapter.Id}", "", default);
            Assert.Equal(ManuscriptCodec.Serialize(release), customState.ManuscriptJson);
        }
        finally
        {
            directory.Delete(recursive: true);
        }

        var archives = new ProjectArchiveService(new ProjectDependencyTraversalService(
            new PassthroughAuthoringMutationFence(), database, export));
        await using var archive = new MemoryStream();
        var written = await archives.WriteAsync(source.Id, ProjectDependencyTraversalPolicy.FullArchive, archive);
        archive.Position = 0;
        var job = await export.CreateImportJobAsync(destination.Id, written.FileName, archive);
        await (await CreateProcessorAsync(db, destination)).RunAsync(job.Id);
        var result = await db.ProjectImportJobs.SingleAsync(j => j.Id == job.Id);
        Assert.True(result.Status is ProjectImportJobStatus.Completed or ProjectImportJobStatus.CompletedWithWarnings,
            result.ErrorMessage);
        var imported = await db.Chapters.SingleAsync(c => c.ProjectId == destination.Id);
        var importedImage = await db.PublishAssets.SingleAsync(a => a.ProjectId == destination.Id);
        var importedStyle = await db.ManuscriptStyleDefinitions.SingleAsync(s => s.ProjectId == destination.Id);
        var copy = VerifyProfile(imported.ManuscriptJson, imported.Id, imported.ManuscriptRevision,
            [new(importedStyle.Id, importedStyle.Name, importedStyle.Kind, importedStyle.SemanticRole,
                JsonSerializer.Deserialize<ManuscriptStyleProperties>(importedStyle.DefinitionJson, ManuscriptCodec.JsonOptions)!,
                importedStyle.Revision)]);
        Assert.NotEqual(picture.Id, importedImage.Id);
        Assert.Equal(importedImage.Id, copy.Content[1].ImageId);
        Assert.Equal(picture.Data, importedImage.Data);
        Assert.Equal(style.Definition, JsonSerializer.Deserialize<ManuscriptStyleProperties>(
            importedStyle.DefinitionJson, ManuscriptCodec.JsonOptions));
        var note = await db.ManuscriptAnnotations.SingleAsync(a => a.ProjectId == destination.Id);
        Assert.Equal(imported.Id, note.ChapterId);
        Assert.Equal(textId, note.StartBlockId);
        Assert.Equal("Check landmark", note.NoteText);
        Assert.Equal(expectedState, note.AnchorState);
        Assert.Equal("shore", note.OriginalQuote);
        Assert.Equal(prefix + "shore", ManuscriptCodec.Text(copy.Content[0]));
        if (expectedState == ManuscriptAnnotationAnchorState.Current)
            Assert.Equal("shore", ManuscriptAnnotationAnchors.ResolveSelection(copy,
                new(note.StartBlockId, note.StartOffset, note.EndBlockId, note.EndOffset)).Quote);
    }

    private static ManuscriptDocument VerifyProfile(string json, Guid id, long revision, ManuscriptStyleView[] styles)
    {
        var original = ManuscriptCodec.Deserialize(json, id, revision);
        var bytes = JsonSerializer.SerializeToUtf8Bytes(ProfileConverter.Write(original, styles));
        var (doc, catalog) = ProfileConverter.Read(JsonSerializer.Deserialize<ProfilePackage>(bytes)!);
        Assert.Equal(ManuscriptCodec.Serialize(original), ManuscriptCodec.Serialize(doc));
        Assert.Equal(styles, catalog);
        Assert.Equal(AgentManuscriptProjection.SerializeDocument(original, "live"),
            AgentManuscriptProjection.SerializeDocument(doc, "live"));
        static string Publish(ManuscriptDocument d) => JsonSerializer.Serialize(d.Content.Select(b =>
            PublicationSemanticPayload.BlockPayload(b, d.ManuscriptId.ToString(), [],
                new Dictionary<string, FormattedCitationCluster>())), ManuscriptCodec.JsonOptions);
        Assert.Equal(Publish(original), Publish(doc));
        return doc;
    }

    private static async Task RehearseProfileSaveAsync(IAppDatabaseOperationFactory database, AppDbContext db,
        Guid project, ManuscriptDocument original, ManuscriptStyleView[] styles,
        string prefix, ManuscriptAnnotationAnchorState expectedState)
    {
        var target = new ProfileChapterTarget(database, styles);
        AuthoringBatchService Service() => new(database, target, new AuthoringMutationContextAccessor(),
            new AuthoringDeltaHistoryRuntime(), new PassthroughAuthoringMutationFence(),
            NullLogger<AuthoringBatchService>.Instance, DefaultProxy<ISemanticImportService>());
        var service = Service();
        var session = await service.OpenSessionAsync(new(project, Guid.NewGuid(), [new($"chapter:{original.ManuscriptId}")]));
        var start = session.Targets.Single();
        var block = original.Content[0];
        var change = new AuthoringOperationV1(0, "replaceInlineContent", block.Id,
            ExpectedElementFingerprint: AuthoringBatchReducer.Fingerprint(block),
            Position: new(original.ManuscriptId, ["document"], block.Id, 0, ManuscriptPositionAffinity.After),
            InlineContent: [new() { Text = prefix }, block.Content[1]]);
        var pending = new AuthoringBatchV1(project, session.SessionId, Guid.NewGuid(), session.NextSequence,
            "", "Edit", [new(0, start.TargetId, start.Revision, start.Generation, start.Fingerprint)], [change]);
        pending = pending with { RequestHash = AuthoringBatchHash.Compute(pending) };
        var journal = JsonSerializer.SerializeToUtf8Bytes(pending, ManuscriptCodec.JsonOptions);
        Task<AuthoringBatchResultV1> Retry() => Service().ApplyBatchAsync(
            JsonSerializer.Deserialize<AuthoringBatchV1>(journal, ManuscriptCodec.JsonOptions)!,
            JsonSerializer.Deserialize<JsonElement>(journal));

        target.Interrupt = true;
        await Assert.ThrowsAsync<OperationCanceledException>(Retry);
        Assert.Empty(await db.AuthoringBatchReceipts.ToListAsync());
        Assert.Equal(start.ManuscriptJson, (await db.Chapters.SingleAsync()).ManuscriptJson);
        Assert.Equal(7, (await db.ManuscriptAnnotations.SingleAsync()).StartOffset);

        target.Interrupt = false;
        var saved = await Retry();
        Assert.Equal(AuthoringBatchStatusV1.Committed, saved.Status);
        var replay = await Retry();
        Assert.Equal(AuthoringBatchStatusV1.Replayed, replay.Status);
        Assert.Equal(saved.ReceiptId, replay.ReceiptId);
        var updated = VerifyProfile(replay.Targets.Single().ManuscriptJson, original.ManuscriptId,
            original.Revision + 1, styles);
        Assert.Equal(prefix + "shore", ManuscriptCodec.Text(updated.Content[0]));
        var anchor = await db.ManuscriptAnnotations.SingleAsync();
        Assert.Equal(expectedState, anchor.AnchorState);
        Assert.Equal(expectedState == ManuscriptAnnotationAnchorState.Current ? prefix.Length : 7, anchor.StartOffset);
        Assert.True(ManuscriptCodec.ContentEquals(original,
            AuthoringBatchReducer.Apply(updated, replay.Inverse.Operations, allowCanonicalInverseOperations: true).Document));
        await service.AcknowledgeReceiptAsync(new(project, session.SessionId, pending.BatchId,
            replay.ReceiptId!.Value, pending.RequestHash));

        var stale = pending with { BatchId = Guid.NewGuid(), Sequence = pending.Sequence + 1 };
        stale = stale with { RequestHash = AuthoringBatchHash.Compute(stale) };
        var conflict = await service.ApplyBatchAsync(stale, JsonSerializer.SerializeToElement(stale, ManuscriptCodec.JsonOptions));
        Assert.Equal(AuthoringBatchStatusV1.Conflict, conflict.Status);
        Assert.Equal(ManuscriptCodec.Serialize(updated), (await db.Chapters.SingleAsync()).ManuscriptJson);
        Assert.NotNull((await db.AuthoringBatchReceipts.SingleAsync()).AcknowledgedAt);
    }

    // Exercise the actual batch transaction and annotation service without starting the editor or indexing.
    private sealed class ProfileChapterTarget(IAppDatabaseOperationFactory database, ManuscriptStyleView[] styles)
        : IAuthoringTargetMutationService
    {
        public bool Interrupt { get; set; }

        public async Task ApplyAsync(Guid projectId, string targetId, long expectedRevision,
            IReadOnlyList<ManuscriptOperation> operations, CancellationToken cancellationToken)
        {
            await using var write = await database.OpenWriteAsync(projectId, cancellationToken);
            var owner = AuthoringPersistence.ParseTarget(projectId, targetId).HistoryTarget.DocumentId;
            var chapter = await write.Db.Chapters.SingleAsync(c => c.Id == owner && c.ProjectId == projectId, cancellationToken);
            var current = VerifyProfile(chapter.ManuscriptJson, owner, expectedRevision, styles);
            var edited = ManuscriptOperations.Apply(current, operations).Document;
            chapter.ManuscriptJson = ManuscriptCodec.Serialize(VerifyProfile(
                ManuscriptCodec.Serialize(edited), owner, edited.Revision, styles));
            chapter.ManuscriptRevision = edited.Revision;
            await new ManuscriptAnnotationService(database, DefaultProxy<IEditorContestMutationGuard>())
                .RebaseForManuscriptMutationAsync(projectId, EditorContentTarget.Core, owner, edited, edited.Revision, cancellationToken);
            await write.SaveChangesAsync(cancellationToken);
            if (Interrupt) throw new OperationCanceledException("Simulated interruption before receipt commit.");
        }

        public Task RefreshAsync(Guid projectId, string targetId, CancellationToken cancellationToken) => Task.CompletedTask;

        public Task ReplaceAsync(Guid projectId, string targetId, long expectedRevision,
            ManuscriptDocument document, CancellationToken cancellationToken) => throw new NotSupportedException();
    }
}
