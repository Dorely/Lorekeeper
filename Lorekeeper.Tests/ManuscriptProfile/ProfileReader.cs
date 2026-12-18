using System.Globalization;
using System.Text;
using System.Xml;
using System.Xml.Linq;
using Lorekeeper.Manuscripts;
using Lorekeeper.Models;
using Block = Lorekeeper.Manuscripts.ManuscriptBlockType;
using Mark = Lorekeeper.Manuscripts.ManuscriptMarkType;

namespace Lorekeeper.Tests.ManuscriptProfile;

internal static partial class ProfileConverter
{
    public static (ManuscriptDocument Document, ManuscriptStyleView[] Styles) Read(ProfilePackage package)
    {
        // This inverse is for trusted prototype output only. Reject any input it would silently drop.
        using var reader = XmlReader.Create(new StringReader(package.Xhtml), new XmlReaderSettings
        {
            DtdProcessing = DtdProcessing.Prohibit, XmlResolver = null, MaxCharactersInDocument = 64 * 1024 * 1024,
        });
        var root = XElement.Load(reader, LoadOptions.PreserveWhitespace);
        if (root.Name != Html + "section") throw new InvalidDataException("Missing XHTML root.");
        var book = ProfileCss.Parse(package.BookCss);
        var styles = package.Catalog.Select(item => new ManuscriptStyleView(item.Id, item.Name, item.Kind,
            item.Role, book.ReadStyle(item.Kind, item.Role), item.Revision)).ToArray();
        var rules = ProfileCss.Parse(package.DocumentCss);
        var notes = root.Element(Html + "section");
        notes?.Remove();
        var document = new ManuscriptDocument
        {
            ManuscriptId = package.DocumentId, Revision = package.Revision,
            Content = ReadBlocks(root, rules),
            Notes = notes?.Elements().Select(note => new ManuscriptNote
            {
                Id = Id(note), Kind = Enum.Parse<ManuscriptNoteKind>(Required(note, "data-kind"), true),
                Content = ReadBlocks(note, rules),
            }).ToList() ?? [],
        };

        var check = Write(document, styles);
        if (check.Xhtml != package.Xhtml || check.DocumentCss != package.DocumentCss || check.BookCss != package.BookCss)
            throw new InvalidDataException("Unsupported or noncanonical profile data. Retain the original package.");
        return (document, styles);
    }

    private static string Required(XElement element, string name) =>
        (string?)element.Attribute(name) ?? throw new InvalidDataException($"Missing {name} on {element.Name.LocalName}.");

    private static string Id(XElement element, string attribute = "id") => DecodeKey(Required(element, attribute));

    private static string DecodeKey(string key)
    {
        if (!key.StartsWith("v7.", StringComparison.Ordinal)) return key;
        string payload = key[3..].Replace('-', '+').Replace('_', '/');
        return Utf8.GetString(Convert.FromBase64String(payload.PadRight((payload.Length + 3) / 4 * 4, '=')));
    }

    private static T? OptionalEnum<T>(XElement node, string name) where T : struct, Enum =>
        node.Attribute(name) is { } value ? Enum.Parse<T>(value.Value, true) : null;

    private static List<ManuscriptBlock> ReadBlocks(XElement parent, ProfileCss rules)
    {
        var blocks = new List<ManuscriptBlock>();
        foreach (var element in parent.Elements())
        {
            if (element.Name.LocalName is "ol" or "ul")
                blocks.AddRange(element.Elements().Select(child => ReadBlock(child, rules)));
            else
                blocks.Add(ReadBlock(element, rules));
        }
        return blocks;
    }

    private static ManuscriptBlock ReadBlock(XElement element, ProfileCss rules)
    {
        string tag = element.Name.LocalName;
        var type = tag switch
        {
            "p" => Block.Paragraph, "h1" or "h2" or "h3" or "h4" or "h5" or "h6" => Block.Heading,
            "hr" => Block.SceneBreak, "blockquote" => Block.BlockQuote, "li" => Block.ListItem,
            "figure" => Block.Figure, "div" => Block.DesignedPage, "table" => Block.Table,
            _ => throw new InvalidDataException($"Unexpected block {tag}."),
        };
        int? level = type == Block.Heading ? tag[1] - '0' : null;
        string[] classes = ((string?)element.Attribute("class") ?? "").Split(' ');
        string? Find(string prefix) => classes.SingleOrDefault(s => s.StartsWith(prefix, StringComparison.Ordinal));

        var block = new ManuscriptBlock
        {
            Id = Id(element), Type = type, HeadingLevel = level,
            StyleRole = Find("p-")?[2..] ?? DefaultRole(type, level),
            ParagraphPresentation = Find("d-") is { } direct ? rules.ReadDirect(direct) : null,
            Language = (string?)element.Attribute("lang"),
            PublicationField = OptionalEnum<PublicationBoundField>(element, "data-field"),
        };
        switch (type)
        {
            case Block.SceneBreak:
                return block;
            case Block.DesignedPage:
                return block with { DesignedPageId = (Guid?)element.Attribute("data-page") };
            case Block.BlockQuote:
                return block with { Content = ReadInline(element.Elements().Single()) };
            case Block.Table:
                return block with { Table = ReadTable(element, rules) };
            case Block.Figure:
                var image = element.Element(Html + "img") ?? throw new InvalidDataException("Missing figure asset.");
                return block with
                {
                    ImageId = Guid.Parse(Required(image, "src")["asset:".Length..]),
                    AltText = (string?)image.Attribute("alt"),
                    Decorative = (bool?)image.Attribute("data-decorative") ?? false,
                    AccessibilityRole = OptionalEnum<FigureAccessibilityRole>(image, "data-role"),
                    FigurePresentation = rules.ReadFrame(Find("f-") ?? throw new InvalidDataException("Missing frame style.")),
                    Content = ReadInline(element.Element(Html + "figcaption")!),
                };
            case Block.ListItem when element.Attribute("data-list") is { } list:
                block = block with
                {
                    List = new()
                    {
                        Id = list.Value, Level = (int)element.Attribute("data-level")!,
                        Ordered = element.Parent?.Name == Html + "ol", Start = (int?)element.Attribute("value"),
                    },
                };
                break;
        }
        return block with { Content = ReadInline(element) };
    }

    private static ManuscriptTable ReadTable(XElement table, ProfileCss rules)
    {
        var weights = Required(table, "data-weights").Split(' ').Select(x => int.Parse(x, CultureInfo.InvariantCulture)).ToList();
        var rows = table.Elements().Single().Elements().ToList();
        if ((long)weights.Count * rows.Count > 1_000_000) throw new InvalidDataException("Prototype table limit exceeded.");
        return new()
        {
            Id = Id(table, "data-table"), HeaderRowCount = (int)table.Attribute("data-headers")!,
            ColumnWidthWeights = weights,
            Rows = rows.Select(row => new ManuscriptTableRow
            {
                Id = Id(row),
                Cells = row.Elements().Select(cell => new ManuscriptTableCell
                {
                    Id = Id(cell), RowSpan = (int?)cell.Attribute("rowspan") ?? 1,
                    ColumnSpan = (int?)cell.Attribute("colspan") ?? 1, Content = ReadBlocks(cell, rules),
                }).ToList(),
            }).ToList(),
        };
    }

    private static List<ManuscriptInline> ReadInline(XElement parent)
    {
        var runs = new List<ManuscriptInline>();
        var text = new StringBuilder();
        foreach (var node in parent.Nodes())
        {
            if (node is XText literal) text.Append(literal.Value);
            else if (node is XElement element && element.Name == Html + "br") text.Append('\n');
            else if (node is XElement inline)
            {
                if (text.Length > 0)
                {
                    runs.Add(new() { Text = text.ToString() });
                    text.Clear();
                }
                runs.Add(ReadRun(inline));
            }
        }
        if (text.Length > 0) runs.Add(new() { Text = text.ToString() });
        return runs;
    }

    private static ManuscriptInline ReadRun(XElement node)
    {
        if (node.Attribute("data-note") != null)
            return new() { Id = Id(node), Type = ManuscriptInlineType.NoteReference, NoteId = Id(node, "data-note") };
        if (node.Attribute("data-citation") != null)
            return new()
            {
                Id = Id(node), Type = ManuscriptInlineType.Citation,
                Citation = new()
                {
                    Items = node.Elements().Select(part => new ManuscriptCitationItem
                    {
                        BibliographicRecordId = (Guid)part.Attribute("data-record")!,
                        SourceLocationId = (Guid?)part.Attribute("data-source"),
                        Prefix = (string?)part.Attribute("data-prefix") ?? "",
                        Suffix = (string?)part.Attribute("data-suffix") ?? "",
                        LocatorLabel = (string?)part.Attribute("data-label") ?? "",
                        LocatorValue = (string?)part.Attribute("data-locator") ?? "",
                    }).ToList(),
                },
            };

        var marks = new List<ManuscriptMark>();
        while (node.Name != Html + "span" || node.HasAttributes)
        {
            marks.Add(node.Name.LocalName switch
            {
                "em" => new() { Type = Mark.Emphasis },
                "strong" => new() { Type = Mark.Strong },
                "u" => new() { Type = Mark.Underline },
                "s" => new() { Type = Mark.Strikethrough },
                "code" => new() { Type = Mark.Code },
                "sup" => new() { Type = Mark.Superscript },
                "sub" => new() { Type = Mark.Subscript },
                "a" => new() { Type = Mark.Link, Value = ReadLink(node) },
                "span" when node.Attribute("lang") is { } lang => new() { Type = Mark.Language, Value = lang.Value },
                "span" when node.Attribute("class") is { } style => new() { Type = Mark.CharacterStyle, Value = style.Value[2..] },
                "span" when node.Attribute("data-caps") != null => new() { Type = Mark.SmallCaps },
                _ => throw new InvalidDataException("Unexpected inline element."),
            });
            if (marks.Count > 11) throw new InvalidDataException("Too many marks.");
            if (node.FirstNode is not XElement child || child.Name == Html + "br") break;
            node = child;
        }
        var text = string.Concat(node.Nodes().Select(part => part switch
        {
            XText literal => literal.Value,
            XElement br when br.Name == Html + "br" => "\n",
            _ => throw new InvalidDataException("Unexpected run boundary."),
        }));
        return new() { Text = text, Marks = marks };
    }

    private static string ReadLink(XElement node)
    {
        var href = Required(node, "href");
        return href.StartsWith('#') ? "#" + DecodeKey(href[1..]) : href;
    }
}
