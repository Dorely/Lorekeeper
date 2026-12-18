using System.Security.Cryptography;
using System.Text;
using System.Xml;
using System.Xml.Linq;
using Lorekeeper.Manuscripts;
using Lorekeeper.Models;
using Block = Lorekeeper.Manuscripts.ManuscriptBlockType;
using Mark = Lorekeeper.Manuscripts.ManuscriptMarkType;

namespace Lorekeeper.Tests.ManuscriptProfile;

internal sealed record StyleHeader(Guid Id, string Name, ManuscriptStyleKind Kind, string Role, long Revision);

internal sealed record ProfilePackage(Guid DocumentId, long Revision, string Xhtml, string DocumentCss,
    string BookCss, StyleHeader[] Catalog);

internal static partial class ProfileConverter
{
    private static readonly XNamespace Html = "http://www.w3.org/1999/xhtml";
    private static readonly UTF8Encoding Utf8 = new(false, true);
    private const string Letters = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

    public static string AllocateId(ISet<string> reserved)
    {
        string id;
        do
        {
            id = RandomNumberGenerator.GetString(Letters, 1)
                + RandomNumberGenerator.GetString(Letters + "0123456789-_", 10);
        }
        while (!reserved.Add(id));
        return id;
    }

    private static string Key(string id) =>
        id.StartsWith("v7.", StringComparison.Ordinal) || id.Any(char.IsWhiteSpace) || id.Any(char.IsControl)
            || id.Contains('\ufffe') || id.Contains('\uffff')
            ? "v7." + Convert.ToBase64String(Utf8.GetBytes(id)).TrimEnd('=').Replace('+', '-').Replace('/', '_')
            : id;

    public static ProfilePackage Write(ManuscriptDocument source, IReadOnlyList<ManuscriptStyleView> styles)
    {
        ManuscriptCodec.Validate(source, source.ManuscriptId, source.Revision);
        ManuscriptStyleService.ValidateDocumentReferences(source, styles);
        var book = new ProfileCss();
        foreach (var style in styles)
        {
            ManuscriptStyleService.ValidateInput(new(style.Id, style.Name, style.Kind, style.SemanticRole, style.Definition));
            book.AddStyle(style);
        }

        var rules = new ProfileCss();
        var root = new XElement(Html + "section");
        WriteBlocks(root, source.Content, rules);
        if (source.Notes.Count > 0)
        {
            var notes = new XElement(Html + "section", new XAttribute("data-notes", "true"));
            foreach (var note in source.Notes)
            {
                var aside = new XElement(Html + "aside", new XAttribute("id", Key(note.Id)),
                    new XAttribute("data-kind", Lower(note.Kind)));
                WriteBlocks(aside, note.Content, rules);
                notes.Add(aside);
            }
            root.Add(notes);
        }

        var text = new StringBuilder();
        using (var writer = XmlWriter.Create(text, new XmlWriterSettings
        {
            OmitXmlDeclaration = true, NewLineHandling = NewLineHandling.Entitize, Indent = false,
        }))
            root.WriteTo(writer);

        return new(source.ManuscriptId, source.Revision, text.ToString(), rules.Serialize(), book.Serialize(),
            styles.Select(s => new StyleHeader(s.Id, s.Name, s.Kind, s.SemanticRole, s.Revision)).ToArray());
    }

    private static string Lower<T>(T value) where T : struct, Enum => value.ToString().ToLowerInvariant();

    private static string DefaultRole(Block type, int? level) => type switch
    {
        Block.Paragraph => "body", Block.Heading => level == 1 ? "chapter-heading" : "subheading",
        Block.SceneBreak => "scene-break", Block.BlockQuote => "block-quote", Block.ListItem => "list-item",
        Block.Figure => "figure-caption", Block.Table => "table", Block.DesignedPage => "designed-page",
        _ => throw new InvalidDataException("Unknown block."),
    };

    private static void WriteBlocks(XElement parent, IEnumerable<ManuscriptBlock> blocks, ProfileCss rules)
    {
        XElement? list = null;
        foreach (var block in blocks)
        {
            string tag = block.Type switch
            {
                Block.Paragraph => "p", Block.Heading => $"h{block.HeadingLevel}", Block.SceneBreak => "hr",
                Block.BlockQuote => "blockquote", Block.ListItem => "li", Block.Figure => "figure",
                Block.DesignedPage => "div", Block.Table => "table",
                _ => throw new InvalidDataException("Unknown block."),
            };
            var element = new XElement(Html + tag, new XAttribute("id", Key(block.Id)));
            var classes = new List<string>();
            if (block.StyleRole != DefaultRole(block.Type, block.HeadingLevel)) classes.Add("p-" + block.StyleRole);
            if (block.ParagraphPresentation is { } direct) classes.Add(rules.Direct(direct));
            if (block.FigurePresentation is { } frame) classes.Add(rules.Frame(frame));
            if (classes.Count > 0) element.SetAttributeValue("class", string.Join(' ', classes.Order(StringComparer.Ordinal)));
            element.SetAttributeValue("lang", block.Language);
            if (block.PublicationField is { } field) element.SetAttributeValue("data-field", Lower(field));

            if (block.Type == Block.ListItem)
            {
                var name = Html + (block.List?.Ordered == true ? "ol" : "ul");
                if (list?.Name != name)
                {
                    list = new XElement(name);
                    parent.Add(list);
                }
                if (block.List is { } item)
                {
                    element.SetAttributeValue("data-list", item.Id);
                    element.SetAttributeValue("data-level", item.Level);
                    element.SetAttributeValue("value", item.Start);
                }
                list.Add(element);
            }
            else
            {
                list = null;
                parent.Add(element);
            }

            var content = element;
            switch (block.Type)
            {
                case Block.SceneBreak:
                    continue;
                case Block.DesignedPage:
                    element.SetAttributeValue("data-page", block.DesignedPageId);
                    continue;
                case Block.Table:
                    WriteTable(element, block.Table!, rules);
                    continue;
                case Block.BlockQuote:
                    content = new XElement(Html + "p");
                    element.Add(content);
                    break;
                case Block.Figure:
                    var image = new XElement(Html + "img", new XAttribute("src", $"asset:{block.ImageId}"));
                    image.SetAttributeValue("alt", block.AltText);
                    if (block.Decorative) image.SetAttributeValue("data-decorative", "true");
                    if (block.AccessibilityRole is { } role) image.SetAttributeValue("data-role", Lower(role));
                    content = new XElement(Html + "figcaption");
                    element.Add(image, content);
                    break;
            }
            foreach (var inline in block.Content) WriteInline(content, inline);
        }
    }

    private static void WriteTable(XElement element, ManuscriptTable table, ProfileCss rules)
    {
        element.SetAttributeValue("data-table", Key(table.Id));
        element.SetAttributeValue("data-headers", table.HeaderRowCount);
        element.SetAttributeValue("data-weights", string.Join(' ', table.ColumnWidthWeights));
        var body = new XElement(Html + "tbody");
        element.Add(body);
        for (int index = 0; index < table.Rows.Count; index++)
        {
            var row = table.Rows[index];
            var tr = new XElement(Html + "tr", new XAttribute("id", Key(row.Id)));
            foreach (var cell in row.Cells)
            {
                var td = new XElement(Html + (index < table.HeaderRowCount ? "th" : "td"),
                    new XAttribute("id", Key(cell.Id)));
                if (cell.RowSpan != 1) td.SetAttributeValue("rowspan", cell.RowSpan);
                if (cell.ColumnSpan != 1) td.SetAttributeValue("colspan", cell.ColumnSpan);
                WriteBlocks(td, cell.Content, rules);
                tr.Add(td);
            }
            body.Add(tr);
        }
    }

    private static void WriteInline(XElement parent, ManuscriptInline inline)
    {
        if (inline.Type == ManuscriptInlineType.NoteReference)
        {
            parent.Add(new XElement(Html + "span", new XAttribute("id", Key(inline.Id!)),
                new XAttribute("data-note", Key(inline.NoteId!))));
            return;
        }
        if (inline.Citation is { } citation)
        {
            var atom = new XElement(Html + "span", new XAttribute("id", Key(inline.Id!)),
                new XAttribute("data-citation", "true"));
            foreach (var item in citation.Items)
            {
                var part = new XElement(Html + "span", new XAttribute("data-record", item.BibliographicRecordId));
                part.SetAttributeValue("data-source", item.SourceLocationId);
                if (item.Prefix.Length > 0) part.SetAttributeValue("data-prefix", item.Prefix);
                if (item.Suffix.Length > 0) part.SetAttributeValue("data-suffix", item.Suffix);
                if (item.LocatorLabel.Length > 0) part.SetAttributeValue("data-label", item.LocatorLabel);
                if (item.LocatorValue.Length > 0) part.SetAttributeValue("data-locator", item.LocatorValue);
                atom.Add(part);
            }
            parent.Add(atom);
            return;
        }

        // Retain the source mark order and even incidental v7 run boundaries for an exact inverse.
        if (inline.Marks.Count == 0 && (inline.Text.Length == 0 || parent.LastNode is XText
            || parent.LastNode is XElement previous && previous.Name == Html + "br"))
        {
            var span = new XElement(Html + "span");
            parent.Add(span);
            parent = span;
        }
        foreach (var mark in inline.Marks)
        {
            var wrapper = mark.Type switch
            {
                Mark.Emphasis => new XElement(Html + "em"),
                Mark.Strong => new XElement(Html + "strong"),
                Mark.Underline => new XElement(Html + "u"),
                Mark.Strikethrough => new XElement(Html + "s"),
                Mark.Code => new XElement(Html + "code"),
                Mark.Superscript => new XElement(Html + "sup"),
                Mark.Subscript => new XElement(Html + "sub"),
                Mark.Link => new XElement(Html + "a", new XAttribute("href",
                    mark.Value!.StartsWith('#') ? "#" + Key(mark.Value[1..]) : mark.Value)),
                Mark.Language => new XElement(Html + "span", new XAttribute("lang", mark.Value!)),
                Mark.SmallCaps => new XElement(Html + "span", new XAttribute("data-caps", "small")),
                Mark.CharacterStyle => new XElement(Html + "span", new XAttribute("class", "c-" + mark.Value)),
                _ => throw new InvalidDataException("Unknown mark."),
            };
            parent.Add(wrapper);
            parent = wrapper;
        }
        bool first = true;
        foreach (var line in inline.Text.Split('\n'))
        {
            if (!first) parent.Add(new XElement(Html + "br"));
            if (line.Length > 0) parent.Add(line);
            first = false;
        }
    }
}
