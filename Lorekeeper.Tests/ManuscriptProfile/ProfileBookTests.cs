using System.Diagnostics;
using System.IO.Compression;
using System.Text;
using System.Text.Json;
using Lorekeeper.Authoring;
using Lorekeeper.Manuscripts;
using Xunit.Abstractions;

namespace Lorekeeper.Tests.ManuscriptProfile;

public sealed class ProfileBookTests(ITestOutputHelper output)
{
    [Theory]
    [InlineData(1, 24)]
    [InlineData(32, 100)]
    public void ProseAndSingleWordEditSurviveConversion(int chapters, int paragraphs)
    {
        var random = new Random(836);
        var docs = Enumerable.Range(0, chapters).Select(_ => Chapter(random, paragraphs)).ToArray();
        var v7 = docs.Select(d => ManuscriptCodec.Serialize(d)).ToArray();
        var packages = docs.Select(d => ProfileConverter.Write(d, [])).ToArray();
        for (var i = 0; i < chapters; i++)
            Assert.Equal(v7[i], ManuscriptCodec.Serialize(ProfileConverter.Read(packages[i]).Document));

        var index = chapters / 2;
        var before = docs[index];
        var block = before.Content[paragraphs / 2];
        var edit = new ReplaceManuscriptBlockText(block.Id, "storm" + block.Content.Single().Text[5..]);
        var after = ManuscriptOperations.Apply(ProfileConverter.Read(packages[index]).Document, [edit]).Document;
        var revised = ProfileConverter.Write(after, []);
        Assert.Equal(ManuscriptCodec.Serialize(ManuscriptOperations.Apply(before, [edit]).Document),
            ManuscriptCodec.Serialize(ProfileConverter.Read(revised).Document));

        if (Environment.GetEnvironmentVariable("LOREKEEPER_PROFILE_MEASURE") != "1") return;

        Size("plain", docs.Select(ManuscriptCodec.ProjectPlainText));
        // For this corpus alone, two flags encode emphasis and direct italic-off.
        Size("tuples", docs.Select(d => JsonSerializer.Serialize(d.Content.Select(b =>
            new object[] { b.Id, b.Content[0].Text, b.Content[0].Marks.Count, b.ParagraphPresentation != null }))));
        Size("v7", v7);
        Size("profile", packages.SelectMany(p => new[] { p.Xhtml, p.DocumentCss, p.BookCss }));
        var legacy = docs.Select(d => d with
        {
            Content = d.Content.Select(b => b with
            {
                Id = new string(random.GetItems("0123456789abcdef".AsSpan(), 32)),
            }).ToList(),
        }).ToArray();
        Size("legacy v7", legacy.Select(d => ManuscriptCodec.Serialize(d)));
        Size("legacy profile", legacy.Select(d => ProfileConverter.Write(d, []))
            .SelectMany(p => new[] { p.Xhtml, p.DocumentCss, p.BookCss }));
        var json = ManuscriptCodec.Serialize(after);
        var state = new AuthoringCanonicalTargetStateV1($"chapter:{after.ManuscriptId}", after.Revision, 0,
            AuthoringPersistence.Fingerprint(json), json, "", ManuscriptTraversal.EnumerateBlocks(after)
                .ToDictionary(b => b.Id, AuthoringBatchReducer.Fingerprint));
        var (forward, inverse) = AuthoringBatchReducer.CreateCanonicalDelta(before, after);
        static int Bytes<T>(T value) => JsonSerializer.SerializeToUtf8Bytes(value, ManuscriptCodec.JsonOptions).Length;
        static int Changed(string a, string b)
        {
            var left = Encoding.UTF8.GetBytes(a);
            var right = Encoding.UTF8.GetBytes(b);
            Assert.Equal(left.Length, right.Length);
            return left.Zip(right).Count(pair => pair.First != pair.Second);
        }
        output.WriteLine($"Changed v7 {Changed(v7[index], json)}, XHTML {Changed(packages[index].Xhtml, revised.Xhtml)}");
        output.WriteLine($"Edit v7 {Encoding.UTF8.GetByteCount(json)}, XHTML {Encoding.UTF8.GetByteCount(revised.Xhtml)}, " +
            $"CSS unchanged {revised.DocumentCss == packages[index].DocumentCss}, " +
            $"target {Bytes(state)}, forward {Bytes(forward)}, inverse {Bytes(inverse)}");
        Time("v7 write", () => { foreach (var d in docs) ManuscriptCodec.Serialize(d); });
        Time("profile write", () => { foreach (var d in docs) ProfileConverter.Write(d, []); });
        Time("v7 read", () =>
        {
            for (var i = 0; i < chapters; i++)
                ManuscriptCodec.Deserialize(v7[i], docs[i].ManuscriptId, docs[i].Revision);
        });
        Time("profile read", () => { foreach (var p in packages) ProfileConverter.Read(p); });
        Time("allocate IDs", () =>
        {
            var reserved = new HashSet<string>(StringComparer.Ordinal);
            for (var i = 0; i < chapters * paragraphs; i++) ProfileConverter.AllocateId(reserved);
        });
    }

    private static ManuscriptDocument Chapter(Random random, int paragraphs)
    {
        const string alphabet = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_";
        var words = ("a boat returned to the harbor before night fell each morning we saw distant mountains " +
            "beyond water where they could find shelter and rest from old winds rising under stars " +
            "as if by chance another sail appeared against cliffs along shore waves broke on rocks " +
            "she had been here once with him when it was cold through every hour of winter " +
            "until at last there came only silence from this side").Split(' ');
        var owner = Guid.ParseExact(random.GetItems("0123456789abcdef".AsSpan(), 32), "N");
        var doc = new ManuscriptDocument { ManuscriptId = owner, Revision = 3 };
        for (var i = 0; i < paragraphs; i++)
        {
            var text = "light " + string.Join(' ', random.GetItems<string>(words, 24)) + ".";
            doc.Content.Add(new()
            {
                Id = new string(random.GetItems(alphabet.AsSpan(0, 52), 1)) + new string(random.GetItems(alphabet.AsSpan(), 10)),
                ParagraphPresentation = i % 23 == 1 ? new() { Italic = false } : null,
                Content = [new() { Text = text, Marks = i % 10 == 3 ? [new() { Type = ManuscriptMarkType.Emphasis }] : [] }],
            });
        }
        return doc;
    }

    private void Size(string label, IEnumerable<string> parts)
    {
        long raw = 0, compressed = 0;
        foreach (var part in parts.Where(s => s.Length != 0))
        {
            var bytes = Encoding.UTF8.GetBytes(part);
            using var stream = new MemoryStream();
            using (var gzip = new GZipStream(stream, CompressionLevel.Optimal, leaveOpen: true)) gzip.Write(bytes);
            raw += bytes.Length;
            compressed += stream.Length;
        }
        output.WriteLine($"{label} raw {raw}, gzip {compressed}");
    }

    private void Time(string label, Action run)
    {
        for (var i = 0; i < 4; i++) run();
        var elapsed = new double[15];
        var bytes = new long[15];
        for (var i = 0; i < elapsed.Length; i++)
        {
            var allocated = GC.GetAllocatedBytesForCurrentThread();
            var start = Stopwatch.GetTimestamp();
            run();
            elapsed[i] = Stopwatch.GetElapsedTime(start).TotalMilliseconds;
            bytes[i] = GC.GetAllocatedBytesForCurrentThread() - allocated;
        }
        output.WriteLine($"{label} median {elapsed.Order().ElementAt(7):F3} ms, {bytes.Order().ElementAt(7)} B");
    }
}
