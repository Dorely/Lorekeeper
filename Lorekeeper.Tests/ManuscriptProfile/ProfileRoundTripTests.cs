using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Xml;
using Lorekeeper.Manuscripts;
using Lorekeeper.Models;
using Xunit.Abstractions;
using Block = Lorekeeper.Manuscripts.ManuscriptBlockType;
using Mark = Lorekeeper.Manuscripts.ManuscriptMarkType;

namespace Lorekeeper.Tests.ManuscriptProfile;

public sealed class ProfileRoundTripTests(ITestOutputHelper output)
{
    private static readonly Guid Owner = Guid.Parse("7127c6e9-0064-4680-8840-7bacf1418510");
    private static readonly Guid Asset = Guid.Parse("4f5636a4-80ae-4511-8461-4240c1d9b6be");

    private static ManuscriptDocument Chapter(params ManuscriptBlock[] blocks) =>
        new() { ManuscriptId = Owner, Revision = 123, Content = [.. blocks] };

    private static ManuscriptBlock Paragraph(string id, string text) =>
        new() { Id = id, Content = [new() { Text = text }] };

    private static ManuscriptInline Run(string text, params Mark[] marks) => new()
    {
        Text = text,
        Marks = marks.Select(mark => new ManuscriptMark
        {
            Type = mark,
            Value = mark switch
            {
                Mark.Link => "https://example.org/a?a=1&b=2",
                Mark.Language => "fr-CA",
                Mark.CharacterStyle => "aside",
                _ => null,
            },
        }).ToList(),
    };

    private static ProfilePackage RoundTrip(ManuscriptDocument document, params ManuscriptStyleView[] styles)
    {
        string original = ManuscriptCodec.Serialize(document);
        var input = ManuscriptCodec.Deserialize(original, document.ManuscriptId, document.Revision);
        var bytes = JsonSerializer.SerializeToUtf8Bytes(ProfileConverter.Write(input, styles));
        var package = JsonSerializer.Deserialize<ProfilePackage>(bytes)!;
        var restored = ProfileConverter.Read(package);
        Assert.Equal(original, ManuscriptCodec.Serialize(restored.Document));
        Assert.Equal(styles, restored.Styles);
        return package;
    }

    [Fact]
    public void Prose_remains_readable_and_markup_carries_the_meaning()
    {
        RoundTrip(Chapter());
        var source = Chapter(new ManuscriptBlock
        {
            Id = "example", Content = [Run("The door was "), Run("blue", Mark.Emphasis), Run(".")],
        });
        var package = RoundTrip(source);
        Assert.Equal("""<section xmlns="http://www.w3.org/1999/xhtml"><p id="example">The door was <em>blue</em>.</p></section>""", package.Xhtml);
        Assert.Empty(package.DocumentCss);
        Assert.Empty(package.BookCss);

        var changed = ProfileConverter.Read(package with { Xhtml = package.Xhtml.Replace("door", "front door") });
        var emphasized = Assert.Single(changed.Document.Content.Single().Content, x => x.Marks.Count != 0);
        Assert.Equal("blue", emphasized.Text);
        Assert.Equal(Mark.Emphasis, Assert.Single(emphasized.Marks).Type);
    }

    [Fact]
    public void Preserve_the_full_v7_vocabulary_including_nested_objects_and_style_exceptions()
    {
        var baseline = CitationPreservationTests.Document(Asset, Owner);
        var item = baseline.Content[0].Content[0].Citation!.Items[0];
        var citation = new ManuscriptInline
        {
            Id = "v7.special", Type = ManuscriptInlineType.Citation, Citation = new()
            {
                Items = [item with { Prefix = "see\t", Suffix = "\r\n& <\"", LocatorLabel = "page" },
                    item with { BibliographicRecordId = Owner, SourceLocationId = null, LocatorValue = "" }],
            },
        };
        var paragraph = new ManuscriptBlock
        {
            Id = "legacy id 📝", StyleRole = "letter", Language = "fr",
            ParagraphPresentation = new()
            {
                FontFamilyKey = $"project:{Asset}", FontSizePoints = 10.125, FontWeight = 900, Italic = false,
                SmallCaps = false, LineHeight = 1.2, Alignment = ParagraphAlignment.End, LeftIndentEm = 0,
                RightIndentEm = 12, FirstLineIndentEm = -1.25, SpacingBeforePoints = 288,
                SpacingAfterPoints = 0, KeepWithNext = false, StartOnNewPage = false,
            },
            Content =
            [
                Run(" \t <>&'\"\u00a0😀 e\u0301\r\n"), Run("adjacent"), Run(""), Run("", Mark.Underline),
                Run("A", Mark.Strong), Run("B", Mark.Strong, Mark.Emphasis), Run("C", Mark.Emphasis),
                Run("sub", Mark.Subscript), Run("sup", Mark.Superscript),
                Run("mot\nsuivant", Mark.CharacterStyle, Mark.Language, Mark.Link, Mark.SmallCaps),
                Run("mono", Mark.Code, Mark.Strikethrough), citation,
                new() { Type = ManuscriptInlineType.NoteReference, Id = "ref", NoteId = "other note" },
                Run("\n"), Run("  "),
            ],
        };
        var list = Paragraph("li", "One") with
        {
            Type = Block.ListItem, List = new() { Id = "L", Ordered = true, Level = 0, Start = 1_000_000 },
        };
        var figure = new ManuscriptBlock
        {
            Id = "fig", Type = Block.Figure, ImageId = Asset, StyleRole = "figure-caption",
            AltText = "Map & legend", AccessibilityRole = FigureAccessibilityRole.Map,
            FigurePresentation = new()
            {
                Placement = FigurePlacementIntent.Float, WidthPercent = 0.5, Alignment = FigureAlignment.End,
                TextWrap = FigureTextWrap.Start, Fit = FigureImageFit.Stretch, CropXPercent = 0,
                CropYPercent = 100, SpacingBeforePoints = 0, SpacingAfterPoints = 288, StartOnNewPage = true,
                KeepWithCaption = false, CaptionPlacement = FigureCaptionPlacement.Hidden,
            },
            Content = [Run("hidden caption", Mark.Emphasis)],
        };
        var page = new ManuscriptBlock { Id = "page1", Type = Block.DesignedPage, DesignedPageId = Owner };
        var doc = baseline with
        {
            Content =
            [
                .. baseline.Content, paragraph, list,
                list with { Id = "nest", List = list.List with { Level = 8, Start = null } },
                list with { Id = "legacy", List = null },
                new() { Id = "empty" }, new() { Id = "scene", Type = Block.SceneBreak, StyleRole = "scene-break" },
                paragraph with { Id = "quote", Type = Block.BlockQuote, Content = [Run("quoted")] },
                figure, page, page with { Id = "page2" },
                .. Enumerable.Range(1, 6).Select(level => Paragraph($"h{level}", "Title") with
                {
                    Type = Block.Heading, HeadingLevel = level, StyleRole = level == 1 ? "chapter-heading" : "heading",
                }),
                .. Enum.GetValues<PublicationBoundField>().Select(field =>
                    Paragraph($"field{field}", "fallback") with { PublicationField = field }),
            ],
            Notes = [.. baseline.Notes, new()
            {
                Id = "other note", Kind = ManuscriptNoteKind.Endnote,
                Content = [figure with { Id = "note-image", AltText = "", Decorative = true },
                    list with { Id = "bullet", List = new() { Id = "L" } }],
            }],
        };
        var named = new ManuscriptStyleView(Owner, "Letter ♥", ManuscriptStyleKind.Paragraph, "letter",
            new("serif", 12, 300, true, true, 1.15, 4, 8, true, "left", 1, 2, -2, true), 9);
        var character = new ManuscriptStyleView(Asset, "Aside", ManuscriptStyleKind.Character, "aside",
            new("mono", 9, 400, false, false, 1.4), 4);
        var package = RoundTrip(doc, named, character);
        Assert.Contains(".p-letter{", package.BookCss);
        Assert.Contains("font-style:italic;", package.BookCss);
        Assert.Contains("font-style:normal;", package.DocumentCss);
        Assert.Contains("object-position:0% 100%;", package.DocumentCss);
        Assert.Contains("object-fit:fill;", package.DocumentCss);
        var allBlocks = ManuscriptTraversal.EnumerateBlocks(doc);
        Assert.Equal(Enum.GetValues<Block>().Order(), allBlocks.Select(b => b.Type).Distinct().Order());
        Assert.Equal(Enum.GetValues<Mark>().Order(), allBlocks.SelectMany(b => b.Content)
            .SelectMany(i => i.Marks).Select(m => m.Type).Distinct().Order());
    }

    [Fact]
    public void Internal_links_and_frame_boundaries_keep_their_targets_even_with_legacy_ids()
    {
        var doc = CitationPreservationTests.Document(Asset, Owner);
        var body = doc.Content[0];
        doc.Content[0] = body with
        {
            Id = "v7.body",
            Content = [Run("A🐙"), .. body.Content, Run("B")],
        };
        doc.Content.Add(new()
        {
            Id = Owner.ToString("N"),
            Content = [new() { Text = "Back", Marks = [new() { Type = Mark.Link, Value = "#v7.body" }] }],
        });
        var package = RoundTrip(doc);
        Assert.Contains("href=\"#v7.djcuYm9keQ\"", package.Xhtml);
        Assert.Contains("id=\"v7.djcuYm9keQ\"", package.Xhtml);
        var restored = ProfileConverter.Read(package).Document;
        var frames = ManuscriptRangeResolver.ResolveBlocks(restored, [new("v7.body", 0, 3), new("v7.body", 3, 4)]);
        Assert.Equal("A🐙", Assert.Single(frames[0].Content).Text);
        Assert.Equal(new[] { "body-citation", "note-ref", null }, frames[1].Content.Select(i => i.Id));
        Assert.Equal(3, Assert.Single(ManuscriptTraversal.NumberNotes(restored)).Position.Offset);
        Assert.Equal(3, ManuscriptTraversal.EnumerateCitations(restored).Count);
    }

    [Fact]
    public void Legacy_upgrades_keep_their_identity_and_formatting_through_the_profile()
    {
        var block = new Dictionary<string, object?>
        {
            ["id"] = Asset.ToString("D"), ["styleRole"] = "body", ["type"] = "paragraph",
            ["content"] = new[] { new { type = "text", text = "Café", marks = new[] { new { type = "strong", value = (string?)null } } } },
        };
        var legacy = new Dictionary<string, object?>
        {
            ["manuscriptId"] = Owner, ["revision"] = 17, ["content"] = new[] { block },
        };
        for (int version = 1; version <= 6; version++)
        {
            legacy["schemaVersion"] = version;
            switch (version)
            {
                case 2:
                    block["headingLevel"] = block["imageId"] = block["altText"] = null;
                    break;
                case 3:
                    block["decorative"] = false;
                    block["language"] = block["figurePresentation"] = block["pageCompositionId"] = null;
                    break;
                case 4:
                    block["paragraphPresentation"] = null;
                    break;
                case 5:
                    block.Remove("pageCompositionId");
                    block["designedPageId"] = null;
                    break;
                case 6:
                    legacy["notes"] = Array.Empty<object>();
                    block["accessibilityRole"] = block["publicationField"] = block["table"] = null;
                    block["content"] = new[] { Run("Café", Mark.Strong) };
                    break;
            }
            string json = JsonSerializer.Serialize(legacy, ManuscriptCodec.JsonOptions);
            string upgraded = version switch
            {
                1 => ManuscriptSchemaUpgrade.UpgradeV1DocumentJson(json, Owner, 17),
                2 => ManuscriptSchemaUpgrade.UpgradeV2DocumentJson(json, Owner, 17),
                3 => ManuscriptSchemaUpgrade.UpgradeV3DocumentJson(json, Owner, 17),
                4 => ManuscriptSchemaUpgrade.UpgradeV4DocumentJson(json, Owner, 17),
                5 => ManuscriptSchemaUpgrade.UpgradeV5DocumentJson(json, Owner, 17),
                _ => ManuscriptSchemaUpgrade.UpgradeV6DocumentJson(json, Owner, 17),
            };
            var package = RoundTrip(ManuscriptCodec.Deserialize(upgraded, Owner, 17));
            Assert.Contains($"<p id=\"{Asset:D}\"><strong>Café</strong></p>", package.Xhtml);
        }
    }

    [Fact]
    public void Splitting_and_rejoining_an_emphasized_word_respects_utf16_boundaries()
    {
        var document = Chapter(new ManuscriptBlock { Id = "a", Content = [Run("🐙blue", Mark.Emphasis)] });
        var saved = ProfileConverter.Read(RoundTrip(document)).Document;
        var start = Assert.Single(ManuscriptTraversal.EnumerateText(saved)).Start;
        Assert.Throws<InvalidDataException>(() => ManuscriptTraversal.Resolve(saved, start with { Offset = 1 }));
        var split = ManuscriptOperations.Apply(saved, [new SplitManuscriptBlock("a", 4)]).Document;
        var reopened = ProfileConverter.Read(RoundTrip(split)).Document;
        Assert.Equal("🐙bl", ManuscriptCodec.Text(reopened.Content[0]));
        Assert.Equal("ue", ManuscriptCodec.Text(reopened.Content[1]));
        var joined = ManuscriptOperations.Apply(reopened, [new MergeManuscriptBlocks("a", reopened.Content[1].Id)]).Document;
        Assert.True(ManuscriptCodec.ContentEquals(document, ProfileConverter.Read(RoundTrip(joined)).Document));
    }

    [Fact]
    public void Grid_identity_and_text_survive_spans_and_merged_headers()
    {
        static ManuscriptTableCell Cell(string id, int rows = 1, int columns = 1) =>
            new() { Id = id, RowSpan = rows, ColumnSpan = columns, Content = [Paragraph("p-" + id, "No.")] };
        RoundTrip(Chapter(new ManuscriptBlock
        {
            Id = "grid", Type = Block.Table, StyleRole = "table",
            Table = new()
            {
                Id = "grid data", ColumnWidthWeights = [4, 2, 1], HeaderRowCount = 1,
                Rows =
                [
                    new() { Id = "r1", Cells = [Cell("a", 2), Cell("b", columns: 2)] },
                    new() { Id = "r2", Cells = [Cell("c"), Cell("d")] },
                ],
            },
        }));
    }

    [Fact]
    public void Figures_and_direct_styles_retain_nondefault_values_across_locales()
    {
        var original = CultureInfo.CurrentCulture;
        try
        {
            CultureInfo.CurrentCulture = CultureInfo.GetCultureInfo("fr-FR");
            var blocks = new List<ManuscriptBlock>();
            foreach (var placement in Enum.GetValues<FigurePlacementIntent>())
            foreach (var caption in Enum.GetValues<FigureCaptionPlacement>())
            {
                int i = blocks.Count;
                blocks.Add(new()
                {
                    Id = $"f{i}", Type = Block.Figure, ImageId = Asset,
                    AccessibilityRole = Enum.GetValues<FigureAccessibilityRole>()[i % 6],
                    FigurePresentation = new()
                    {
                        Placement = placement, CaptionPlacement = caption, Fit = (FigureImageFit)(i % 3),
                        Alignment = (FigureAlignment)(i % 3), TextWrap = placement == FigurePlacementIntent.Float
                            ? FigureTextWrap.End : FigureTextWrap.None, WidthPercent = 100.0 / (i + 1),
                    },
                });
            }
            foreach (var alignment in Enum.GetValues<ParagraphAlignment>())
                blocks.Add(Paragraph(alignment.ToString(), "") with
                {
                    ParagraphPresentation = new() { Alignment = alignment, KeepWithNext = true, StartOnNewPage = true },
                });
            blocks.Add(Paragraph("empty-format", "") with { ParagraphPresentation = new() });
            RoundTrip(Chapter([.. blocks]));
        }
        finally
        {
            CultureInfo.CurrentCulture = original;
        }
    }

    [Fact]
    public void Reject_unsupported_input_instead_of_losing_edits()
    {
        var source = Chapter(Paragraph("b1", "No.") with { ParagraphPresentation = new() { Italic = false } });
        var package = RoundTrip(source);
        Assert.Throws<InvalidDataException>(() => ProfileConverter.Read(package with
        {
            Xhtml = package.Xhtml.Replace("<p ", """<p data-unknown="future" """),
        }));
        Assert.Throws<InvalidDataException>(() => ProfileConverter.Read(package with
        {
            DocumentCss = package.DocumentCss.Replace("normal;", "normal;unknown:12pt;"),
        }));
        Assert.Throws<XmlException>(() => ProfileConverter.Read(package with
        {
            Xhtml = "<!DOCTYPE section>" + package.Xhtml,
        }));
        Assert.Throws<InvalidDataException>(() => ProfileConverter.Read(package with { DocumentCss = "" }));
        Assert.Throws<InvalidDataException>(() => ProfileConverter.Write(Chapter(source.Content[0], source.Content[0]), []));
    }

    [Fact]
    public void New_keys_survive_insertion_moves_and_duplicate_prose()
    {
        var keys = new HashSet<string>(StringComparer.Ordinal);
        var blocks = Enumerable.Range(0, 1000).Select(i => new ManuscriptBlock
        {
            Id = ProfileConverter.AllocateId(keys),
            Content = i % 5 == 0 ? [Run(new string('a', 30)), Run(new string('b', 10), Mark.Emphasis),
                Run(new string('c', 80))] : [Run(new string('a', 120))],
        }).ToArray();
        Assert.Equal(1000, keys.Count);
        Assert.All(keys, key => Assert.Matches("^[A-Za-z][A-Za-z0-9_-]{10}$", key));
        var source = Chapter(blocks);
        var package = RoundTrip(source);
        var reloaded = ProfileConverter.Read(package).Document;
        string freshId = ProfileConverter.AllocateId(keys);
        var edited = ManuscriptOperations.Apply(reloaded, [
            new InsertManuscriptBlock(0, Block.Paragraph, "A new paragraph", BlockId: freshId),
            new MoveManuscriptBlock(blocks[2].Id, 0),
            new ReplaceManuscriptBlockText(blocks[1].Id, "Edited")]);
        var result = ProfileConverter.Read(RoundTrip(edited.Document)).Document;
        Assert.Equal(blocks[2].Id, result.Content[0].Id);
        Assert.Equal(freshId, result.Content[1].Id);
        Assert.Equal("Edited", ManuscriptCodec.Text(result.Content.Single(b => b.Id == blocks[1].Id)));
        output.WriteLine("1000 blocks, v7 JSON {0} bytes, XHTML {1} bytes, CSS {2} bytes",
            Encoding.UTF8.GetByteCount(ManuscriptCodec.Serialize(source)), Encoding.UTF8.GetByteCount(package.Xhtml),
            Encoding.UTF8.GetByteCount(package.DocumentCss + package.BookCss));
    }
}
