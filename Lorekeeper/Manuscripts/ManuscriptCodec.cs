using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;

namespace Lorekeeper.Manuscripts;

public static partial class ManuscriptCodec
{
    private const string MigrationNamespace = "lorekeeper-manuscript-v1";

    public static readonly JsonSerializerOptions JsonOptions = new(JsonSerializerDefaults.Web)
    {
        Converters = { new JsonStringEnumConverter(JsonNamingPolicy.CamelCase, allowIntegerValues: false) },
        WriteIndented = false,
    };
    private static readonly JsonSerializerOptions StrictManuscriptJsonOptions = new(JsonOptions)
    {
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
    };

    public static ManuscriptDocument CreateEmpty(Guid manuscriptId, long revision = 0) =>
        new()
        {
            ManuscriptId = manuscriptId,
            Revision = revision,
        };

    public static ManuscriptDocument FromPlainText(
        Guid manuscriptId,
        string? plainText,
        long revision = 1,
        bool deterministicIds = false)
    {
        var normalized = NormalizePlainText(plainText);
        var segments = string.IsNullOrEmpty(normalized)
            ? []
            : BlankLineRegex().Split(normalized).ToList();
        var blocks = new List<ManuscriptBlock>(segments.Count);
        for (var index = 0; index < segments.Count; index++)
        {
            var segment = segments[index];
            var isSceneBreak = IsSceneBreak(segment);
            var type = isSceneBreak ? ManuscriptBlockType.SceneBreak : ManuscriptBlockType.Paragraph;
            blocks.Add(new ManuscriptBlock
            {
                Id = deterministicIds
                    ? DeterministicBlockId(manuscriptId, index, type, segment)
                    : Guid.NewGuid().ToString("N"),
                Type = type,
                StyleRole = isSceneBreak ? ManuscriptStyleRoles.SceneBreak : ManuscriptStyleRoles.Body,
                Content = isSceneBreak
                    ? []
                    : [new ManuscriptInline { Text = segment }],
            });
        }

        return new ManuscriptDocument
        {
            ManuscriptId = manuscriptId,
            Revision = revision,
            Content = blocks,
        };
    }

    public static ManuscriptDocument ReparsePreservingBlockIds(
        ManuscriptDocument source,
        string? plainText)
    {
        var parsed = FromPlainText(source.ManuscriptId, plainText, checked(source.Revision + 1));
        var matches = LongestCommonSubsequence(
            source.Content.Select(BlockSignature).ToList(),
            parsed.Content.Select(BlockSignature).ToList());
        foreach (var (sourceIndex, parsedIndex) in matches)
            parsed.Content[parsedIndex] = source.Content[sourceIndex];

        PreserveChangedBlockIds(source.Content, parsed.Content, matches);
        Validate(parsed, source.ManuscriptId, parsed.Revision);
        return parsed;
    }

    public static string Serialize(ManuscriptDocument document)
    {
        Validate(document, document.ManuscriptId, document.Revision);
        return JsonSerializer.Serialize(document, JsonOptions);
    }

    public static ManuscriptDocument Deserialize(
        string json,
        Guid expectedManuscriptId,
        long expectedRevision)
    {
        var document = Deserialize(json);
        Validate(document, expectedManuscriptId, expectedRevision);
        return document;
    }

    public static ManuscriptDocument Deserialize(string json)
    {
        ManuscriptDocument document;
        try
        {
            document = JsonSerializer.Deserialize<ManuscriptDocument>(json, StrictManuscriptJsonOptions)
                ?? throw new InvalidDataException("The manuscript document is null.");
        }
        catch (JsonException exception)
        {
            throw new InvalidDataException("The manuscript document is malformed.", exception);
        }

        Validate(document, document.ManuscriptId, document.Revision);
        return document;
    }

    public static void Validate(
        ManuscriptDocument document,
        Guid expectedManuscriptId,
        long expectedRevision)
    {
        if (document.SchemaVersion != ManuscriptDocument.CurrentSchemaVersion)
            throw new InvalidDataException($"Unsupported manuscript schema version {document.SchemaVersion}.");
        if (document.ManuscriptId != expectedManuscriptId)
            throw new InvalidDataException("The manuscript ID does not match its owning chapter.");
        if (document.Revision < 0)
            throw new InvalidDataException("The manuscript revision cannot be negative.");
        if (document.Revision != expectedRevision)
            throw new InvalidDataException("The manuscript revision does not match its owning chapter.");
        if (document.Content is null)
            throw new InvalidDataException("The manuscript content collection is required.");

        var ids = new HashSet<string>(StringComparer.Ordinal);
        foreach (var block in document.Content)
        {
            if (block is null)
                throw new InvalidDataException("The manuscript cannot contain a null block.");
            if (string.IsNullOrWhiteSpace(block.Id) || !ids.Add(block.Id))
                throw new InvalidDataException("Manuscript block IDs must be non-empty and unique.");
            if (!ContainsOnlyXmlCharacters(block.Id))
                throw new InvalidDataException("Manuscript block IDs must contain only XML-safe characters.");
            if (!Enum.IsDefined(block.Type))
                throw new InvalidDataException($"Block {block.Id} has an unsupported block type.");
            ManuscriptLists.Validate(block);
            if (string.IsNullOrWhiteSpace(block.StyleRole))
                throw new InvalidDataException($"Block {block.Id} has no semantic style role.");
            if (!ManuscriptSemanticRoles.IsValid(block.StyleRole))
            {
                throw new InvalidDataException(
                    $"Block {block.Id} has an invalid semantic style role. Roles must be lowercase hyphenated identifiers.");
            }
            if (block.Type == ManuscriptBlockType.Heading
                && block.HeadingLevel is not (>= 1 and <= 6))
            {
                throw new InvalidDataException($"Heading block {block.Id} requires a level from 1 through 6.");
            }
            if (block.Type != ManuscriptBlockType.Heading && block.HeadingLevel is not null)
                throw new InvalidDataException($"Non-heading block {block.Id} cannot contain a heading level.");
            if (block.Content is null)
                throw new InvalidDataException($"Block {block.Id} has no inline-content collection.");
            if (block.Type is ManuscriptBlockType.SceneBreak or ManuscriptBlockType.DesignedPage or ManuscriptBlockType.Table
                && block.Content.Count != 0)
            {
                throw new InvalidDataException($"Non-flowing block {block.Id} cannot contain inline text.");
            }
            if (block.Type == ManuscriptBlockType.Figure
                && (block.ImageId is null || block.ImageId == Guid.Empty))
            {
                throw new InvalidDataException(
                    $"Figure block {block.Id} requires a project image.");
            }
            if (block.Type == ManuscriptBlockType.Figure && block.Decorative && !string.IsNullOrWhiteSpace(block.AltText))
                throw new InvalidDataException($"Decorative figure block {block.Id} cannot carry alternative text.");
            if (block.Type == ManuscriptBlockType.Figure)
                ValidateFigurePresentation(block);
            if (block.AltText is not null && !ContainsOnlyXmlCharacters(block.AltText))
                throw new InvalidDataException($"Figure block {block.Id} contains XML-forbidden alternative text.");
            if (block.Language is not null
                && (string.IsNullOrWhiteSpace(block.Language) || block.Language.Length > 35))
                throw new InvalidDataException($"Block {block.Id} language must be a compact BCP 47 tag.");
            if (block.Type != ManuscriptBlockType.Figure
                && (block.ImageId is not null || block.AltText is not null
                    || block.Decorative || block.AccessibilityRole is not null
                    || block.FigurePresentation is not null))
            {
                throw new InvalidDataException(
                    $"Non-figure block {block.Id} cannot contain figure image metadata.");
            }
            if (block.Type == ManuscriptBlockType.DesignedPage
                && (block.DesignedPageId is not { } pageId || pageId == Guid.Empty))
            {
                throw new InvalidDataException($"Designed-page block {block.Id} requires a Designed Page ID.");
            }
            if (block.Type != ManuscriptBlockType.DesignedPage && block.DesignedPageId is not null)
                throw new InvalidDataException($"Block {block.Id} cannot reference a Designed Page.");
            ValidateParagraphPresentation(block);
            foreach (var inline in block.Content)
            {
                if (inline is null || inline.Text is null || inline.Marks is null)
                    throw new InvalidDataException($"Block {block.Id} contains an incomplete inline node.");
                if (!Enum.IsDefined(inline.Type))
                    throw new InvalidDataException($"Block {block.Id} contains an unsupported inline type.");
                if (inline.Type == ManuscriptInlineType.Text
                    && (inline.Id is not null || inline.NoteId is not null || inline.Citation is not null))
                {
                    throw new InvalidDataException($"Text in block {block.Id} cannot carry atom identity metadata.");
                }
                if (!ContainsOnlyXmlCharacters(inline.Text))
                    throw new InvalidDataException($"Block {block.Id} contains XML-forbidden text.");
                if (ContainsBlockDelimiter(inline.Text))
                    throw new InvalidDataException($"Block {block.Id} contains a paragraph delimiter.");
                if (inline.Marks.Any(mark => mark is null))
                    throw new InvalidDataException($"Block {block.Id} contains a null inline mark.");
                if (inline.Marks.Any(mark => !Enum.IsDefined(mark.Type)))
                    throw new InvalidDataException($"Block {block.Id} contains an unsupported inline mark.");
                if (inline.Marks.Any(mark =>
                        mark.Value is not null && !ContainsOnlyXmlCharacters(mark.Value)))
                {
                    throw new InvalidDataException(
                        $"Block {block.Id} contains an inline-mark value with XML-forbidden characters.");
                }
                if (inline.Marks.GroupBy(mark => mark.Type).Any(group => group.Count() > 1))
                    throw new InvalidDataException($"Block {block.Id} contains duplicate inline marks.");
                if (inline.Marks.Any(mark =>
                        mark.Type is ManuscriptMarkType.Link
                            or ManuscriptMarkType.Language
                            or ManuscriptMarkType.CharacterStyle
                        && string.IsNullOrWhiteSpace(mark.Value)))
                {
                    throw new InvalidDataException(
                        $"Block {block.Id} contains a value-bearing mark without a value.");
                }
                if (inline.Marks.Any(mark =>
                        mark.Type == ManuscriptMarkType.CharacterStyle
                        && !ManuscriptSemanticRoles.IsValid(mark.Value)))
                {
                    throw new InvalidDataException(
                        $"Block {block.Id} contains an invalid character-style semantic role.");
                }
                if (inline.Marks.Any(mark =>
                        mark.Type is not (
                            ManuscriptMarkType.Link
                            or ManuscriptMarkType.Language
                            or ManuscriptMarkType.CharacterStyle)
                        && mark.Value is not null))
                {
                    throw new InvalidDataException(
                        $"Block {block.Id} contains a value on a flag-style inline mark.");
                }
                if (inline.Marks.Any(mark =>
                        mark.Type == ManuscriptMarkType.Link
                        && mark.Value is { } link
                        && !IsSafeLink(link)))
                {
                    throw new InvalidDataException(
                        $"Block {block.Id} contains an unsafe link protocol.");
                }
                if (inline.Marks.Any(mark =>
                        mark.Type == ManuscriptMarkType.Language
                        && mark.Value is { } language
                        && !LanguageTagRegex().IsMatch(language)))
                {
                    throw new InvalidDataException(
                        $"Block {block.Id} contains an invalid BCP-47 language tag.");
                }
                if (inline.Marks.Any(mark => mark.Type == ManuscriptMarkType.Superscript)
                    && inline.Marks.Any(mark => mark.Type == ManuscriptMarkType.Subscript))
                {
                    throw new InvalidDataException(
                        $"Block {block.Id} contains conflicting superscript and subscript marks.");
                }
            }
        }
        foreach (var table in document.Content.Where(block => block.Table is not null).Select(block => block.Table!))
        foreach (var row in table.Rows)
        foreach (var cell in row.Cells)
            ValidateNestedBlocks(cell.Content);
        foreach (var note in document.Notes)
            ValidateNestedBlocks(note.Content);
        RichManuscriptValidator.Validate(document);
    }

    private static void ValidateNestedBlocks(IEnumerable<ManuscriptBlock> blocks)
    {
        foreach (var block in blocks)
        {
            if (block is null || string.IsNullOrWhiteSpace(block.Id) || !ContainsOnlyXmlCharacters(block.Id))
                throw new InvalidDataException("Nested manuscript block IDs must be non-empty and XML-safe.");
            ManuscriptLists.Validate(block);
            if (!Enum.IsDefined(block.Type) || string.IsNullOrWhiteSpace(block.StyleRole)
                || !ManuscriptSemanticRoles.IsValid(block.StyleRole))
                throw new InvalidDataException($"Nested block {block.Id} has an invalid type or semantic style role.");
            if (block.Type == ManuscriptBlockType.Heading && block.HeadingLevel is not (>= 1 and <= 6)
                || block.Type != ManuscriptBlockType.Heading && block.HeadingLevel is not null)
                throw new InvalidDataException($"Nested block {block.Id} has an invalid heading level.");
            if (block.Content is null)
                throw new InvalidDataException($"Nested block {block.Id} has no inline-content collection.");
            if (block.Type is ManuscriptBlockType.SceneBreak or ManuscriptBlockType.DesignedPage or ManuscriptBlockType.Table
                && block.Content.Count != 0)
                throw new InvalidDataException($"Nested non-flowing block {block.Id} cannot contain inline text.");
            if (block.Type == ManuscriptBlockType.Figure)
            {
                if (block.ImageId is null || block.ImageId == Guid.Empty)
                    throw new InvalidDataException($"Nested figure block {block.Id} requires a project image.");
                if (block.Decorative && !string.IsNullOrWhiteSpace(block.AltText))
                    throw new InvalidDataException($"Decorative nested figure block {block.Id} cannot carry alternative text.");
                ValidateFigurePresentation(block);
            }
            else if (block.ImageId is not null || block.AltText is not null || block.Decorative
                || block.AccessibilityRole is not null || block.FigurePresentation is not null)
                throw new InvalidDataException($"Nested non-figure block {block.Id} cannot contain figure metadata.");
            if (block.AltText is not null && !ContainsOnlyXmlCharacters(block.AltText))
                throw new InvalidDataException($"Nested figure block {block.Id} contains XML-forbidden alternative text.");
            if (block.Language is not null
                && (string.IsNullOrWhiteSpace(block.Language) || block.Language.Length > 35))
                throw new InvalidDataException($"Nested block {block.Id} language must be a compact BCP 47 tag.");
            if (block.DesignedPageId is not null)
                throw new InvalidDataException($"Nested block {block.Id} cannot reference a Designed Page.");
            ValidateParagraphPresentation(block);
            ValidateNestedInlines(block);
            if (block.Table is { } table)
            {
                foreach (var row in table.Rows)
                foreach (var cell in row.Cells)
                    ValidateNestedBlocks(cell.Content);
            }
        }
    }

    private static void ValidateNestedInlines(ManuscriptBlock block)
    {
        foreach (var inline in block.Content)
        {
            if (inline is null || inline.Text is null || inline.Marks is null || !Enum.IsDefined(inline.Type))
                throw new InvalidDataException($"Nested block {block.Id} contains an incomplete inline node.");
            if (inline.Type == ManuscriptInlineType.Text
                && (inline.Id is not null || inline.NoteId is not null || inline.Citation is not null))
                throw new InvalidDataException($"Text in nested block {block.Id} cannot carry atom identity metadata.");
            if (!ContainsOnlyXmlCharacters(inline.Text) || ContainsBlockDelimiter(inline.Text))
                throw new InvalidDataException($"Nested block {block.Id} contains invalid text.");
            if (inline.Marks.Any(mark => mark is null || !Enum.IsDefined(mark.Type)))
                throw new InvalidDataException($"Nested block {block.Id} contains an invalid inline mark.");
            if (inline.Marks.GroupBy(mark => mark.Type).Any(group => group.Count() > 1))
                throw new InvalidDataException($"Nested block {block.Id} contains duplicate inline marks.");
            foreach (var mark in inline.Marks)
            {
                if (mark.Value is not null && !ContainsOnlyXmlCharacters(mark.Value))
                    throw new InvalidDataException($"Nested block {block.Id} contains an XML-forbidden mark value.");
                if (mark.Type is ManuscriptMarkType.Link or ManuscriptMarkType.Language or ManuscriptMarkType.CharacterStyle
                    && string.IsNullOrWhiteSpace(mark.Value))
                    throw new InvalidDataException($"Nested block {block.Id} contains a value-bearing mark without a value.");
                if (mark.Type is not (ManuscriptMarkType.Link or ManuscriptMarkType.Language or ManuscriptMarkType.CharacterStyle)
                    && mark.Value is not null)
                    throw new InvalidDataException($"Nested block {block.Id} contains a value on a flag-style mark.");
                if (mark.Type == ManuscriptMarkType.Link && mark.Value is { } link && !IsSafeLink(link))
                    throw new InvalidDataException($"Nested block {block.Id} contains an unsafe link protocol.");
                if (mark.Type == ManuscriptMarkType.Language && mark.Value is { } language
                    && !LanguageTagRegex().IsMatch(language))
                    throw new InvalidDataException($"Nested block {block.Id} contains an invalid BCP-47 language tag.");
                if (mark.Type == ManuscriptMarkType.CharacterStyle && !ManuscriptSemanticRoles.IsValid(mark.Value))
                    throw new InvalidDataException($"Nested block {block.Id} contains an invalid character style.");
            }
            if (inline.Marks.Any(mark => mark.Type == ManuscriptMarkType.Superscript)
                && inline.Marks.Any(mark => mark.Type == ManuscriptMarkType.Subscript))
                throw new InvalidDataException($"Nested block {block.Id} contains conflicting superscript and subscript marks.");
        }
    }

    public static string ProjectPlainText(ManuscriptDocument document) =>
        string.Join(
            "\n\n",
            ProjectBlocks(document.Content).Concat(
                document.Notes.SelectMany(note => ProjectBlocks(note.Content))));

    private static IEnumerable<string> ProjectBlocks(IEnumerable<ManuscriptBlock> blocks)
    {
        foreach (var block in blocks)
        {
            if (block.Type == ManuscriptBlockType.DesignedPage)
                continue;
            if (block.Type == ManuscriptBlockType.Table && block.Table is { } table)
            {
                foreach (var row in table.Rows)
                    yield return string.Join("\t", row.Cells.Select(cell => string.Join("\n", ProjectBlocks(cell.Content))));
                continue;
            }
            yield return block.Type == ManuscriptBlockType.SceneBreak ? "***" : Text(block);
        }
    }

    public static string ProjectPlainText(string json, Guid manuscriptId, long revision) =>
        ProjectPlainText(Deserialize(json, manuscriptId, revision));

    public static string NormalizePlainText(string? value)
    {
        if (string.IsNullOrEmpty(value))
            return string.Empty;

        var normalized = value.Replace("\r\n", "\n", StringComparison.Ordinal)
            .Replace('\r', '\n')
            .Trim('\n');
        return BlankRunRegex().Replace(normalized, "\n\n");
    }

    public static string HashPlainText(string? value)
    {
        var bytes = Encoding.UTF8.GetBytes(NormalizePlainText(value));
        return Convert.ToHexStringLower(SHA256.HashData(bytes));
    }

    public static string CanonicalizePlainText(string? value) =>
        ProjectPlainText(FromPlainText(Guid.Empty, value, revision: 0, deterministicIds: true));

    internal static bool ContainsBlockDelimiter(string value) =>
        value.AsSpan().IndexOfAny('\r', '\n') >= 0
        && BlankLineRegex().IsMatch(value.Replace("\r\n", "\n", StringComparison.Ordinal).Replace('\r', '\n'));

    // A rich editor has already supplied the block boundaries. Keep adjacent hard
    // breaks in separate runs so even strict v7 readers can open the result.
    internal static void PreserveHardBreaks(List<ManuscriptInline> content)
    {
        List<ManuscriptInline>? separated = null;
        for (var index = 0; index < content.Count; index++)
        {
            var inline = content[index];
            if (inline.Type != ManuscriptInlineType.Text || inline.Text?.Contains('\n') != true
                || !HardBreakBoundary().IsMatch(inline.Text))
            {
                separated?.Add(inline);
                continue;
            }
            separated ??= content.GetRange(0, index);
            foreach (var run in HardBreakBoundary().Split(inline.Text))
                separated.Add(inline with { Text = run, Marks = [.. inline.Marks] });
        }
        if (separated is null) return;
        content.Clear();
        content.AddRange(separated);
    }

    internal static bool ContainsOnlyXmlCharacters(string value)
    {
        for (var index = 0; index < value.Length; index++)
        {
            var character = value[index];
            int codePoint;
            if (char.IsHighSurrogate(character))
            {
                if (index + 1 >= value.Length || !char.IsLowSurrogate(value[index + 1]))
                    return false;
                codePoint = char.ConvertToUtf32(character, value[++index]);
            }
            else if (char.IsLowSurrogate(character))
            {
                return false;
            }
            else
            {
                codePoint = character;
            }

            if (codePoint is 0x9 or 0xA or 0xD)
                continue;
            if (codePoint is >= 0x20 and <= 0xD7FF
                or >= 0xE000 and <= 0xFFFD
                or >= 0x10000 and <= 0x10FFFF)
            {
                continue;
            }
            return false;
        }
        return true;
    }

    public static string Text(ManuscriptBlock block) =>
        block.Type == ManuscriptBlockType.SceneBreak
            ? "***"
            : block.Type == ManuscriptBlockType.Table && block.Table is { } table
                ? string.Join("\n", table.Rows.Select(row =>
                    string.Join("\t", row.Cells.Select(cell => string.Join("\n", ProjectBlocks(cell.Content))))))
            : string.Concat(block.Content.Select(inline => inline.Text));

    public static bool ContentEquals(ManuscriptDocument left, ManuscriptDocument right) =>
        string.Equals(
            JsonSerializer.Serialize(left.Content, JsonOptions),
            JsonSerializer.Serialize(right.Content, JsonOptions),
            StringComparison.Ordinal)
        && string.Equals(
            JsonSerializer.Serialize(left.Notes, JsonOptions),
            JsonSerializer.Serialize(right.Notes, JsonOptions),
            StringComparison.Ordinal);
    private static bool IsSceneBreak(string value)
    {
        var compact = string.Concat(value.Where(character => !char.IsWhiteSpace(character)));
        return compact is "***" or "###";
    }

    private static bool IsSafeLink(string value)
    {
        if (value.StartsWith('#'))
            return FragmentLinkRegex().IsMatch(value);
        return Uri.TryCreate(value, UriKind.Absolute, out var uri)
            && uri.Scheme is "http" or "https" or "mailto" or "tel";
    }

    private static void ValidateFigurePresentation(ManuscriptBlock block)
    {
        var presentation = block.FigurePresentation
            ?? throw new InvalidDataException($"Figure block {block.Id} requires presentation settings.");
        if (!Enum.IsDefined(presentation.Placement)
            || !Enum.IsDefined(presentation.Alignment)
            || !Enum.IsDefined(presentation.TextWrap)
            || !Enum.IsDefined(presentation.Fit)
            || !Enum.IsDefined(presentation.CaptionPlacement))
        {
            throw new InvalidDataException($"Figure block {block.Id} contains unsupported presentation settings.");
        }
        if (presentation.WidthPercent is <= 0 or > 100
            || presentation.CropXPercent is < 0 or > 100
            || presentation.CropYPercent is < 0 or > 100
            || presentation.SpacingBeforePoints is < 0 or > 288
            || presentation.SpacingAfterPoints is < 0 or > 288)
        {
            throw new InvalidDataException($"Figure block {block.Id} contains out-of-range presentation values.");
        }
        if (presentation.Placement == FigurePlacementIntent.Float
            && presentation.TextWrap == FigureTextWrap.None)
        {
            throw new InvalidDataException($"Floating figure block {block.Id} requires a text-wrap side.");
        }
    }

    private static void ValidateParagraphPresentation(ManuscriptBlock block)
    {
        var presentation = block.ParagraphPresentation;
        if (presentation is null)
            return;
        if (block.Type is ManuscriptBlockType.SceneBreak or ManuscriptBlockType.Figure or ManuscriptBlockType.DesignedPage or ManuscriptBlockType.Table)
            throw new InvalidDataException($"Block {block.Id} cannot contain paragraph presentation settings.");
        if (presentation.Alignment is { } alignment && !Enum.IsDefined(alignment))
            throw new InvalidDataException($"Block {block.Id} has an unsupported paragraph alignment.");
        if (presentation.FontFamilyKey is { } fontFamily
            && (!string.Equals(fontFamily, fontFamily.Trim(), StringComparison.Ordinal)
                || !ManuscriptStyleService.IsSupportedFontKey(fontFamily)))
            throw new InvalidDataException($"Block {block.Id} has an unsupported font family.");
        if (presentation.FontSizePoints is <= 0 or > 288
            || presentation.FontWeight is int fontWeight
                && (fontWeight is < 100 or > 900 || fontWeight % 100 != 0)
            || presentation.LineHeight is <= 0 or > 5
            || presentation.LeftIndentEm is < 0 or > 12
            || presentation.RightIndentEm is < 0 or > 12
            || presentation.FirstLineIndentEm is < -12 or > 12
            || presentation.SpacingBeforePoints is < 0 or > 288
            || presentation.SpacingAfterPoints is < 0 or > 288)
        {
            throw new InvalidDataException($"Block {block.Id} contains out-of-range paragraph presentation values.");
        }
    }

    private static string DeterministicBlockId(
        Guid manuscriptId,
        int index,
        ManuscriptBlockType type,
        string text)
    {
        var source = $"{MigrationNamespace}\n{manuscriptId:N}\n{index}\n{type}\n{text}";
        return Convert.ToHexStringLower(SHA256.HashData(Encoding.UTF8.GetBytes(source)))[..32];
    }

    private static string BlockSignature(ManuscriptBlock block) =>
        $"{block.Type}\0{Text(block)}";

    private static void PreserveChangedBlockIds(
        IReadOnlyList<ManuscriptBlock> source,
        IList<ManuscriptBlock> parsed,
        IReadOnlyList<(int SourceIndex, int ParsedIndex)> matches)
    {
        var anchors = new List<(int SourceIndex, int ParsedIndex)>
        {
            (-1, -1),
        };
        anchors.AddRange(matches);
        anchors.Add((source.Count, parsed.Count));

        for (var anchorIndex = 0; anchorIndex < anchors.Count - 1; anchorIndex++)
        {
            var current = anchors[anchorIndex];
            var next = anchors[anchorIndex + 1];
            var sourceCount = next.SourceIndex - current.SourceIndex - 1;
            var parsedCount = next.ParsedIndex - current.ParsedIndex - 1;
            if (sourceCount != parsedCount)
                continue;

            for (var offset = 1; offset <= sourceCount; offset++)
            {
                var sourceBlock = source[current.SourceIndex + offset];
                var parsedIndex = current.ParsedIndex + offset;
                var parsedBlock = parsed[parsedIndex];
                if (sourceBlock.Type != parsedBlock.Type)
                    continue;

                parsed[parsedIndex] = parsedBlock with
                {
                    Id = sourceBlock.Id,
                    StyleRole = sourceBlock.StyleRole,
                    Content = sourceBlock.Type == ManuscriptBlockType.SceneBreak
                        ? parsedBlock.Content
                        : TransferInlineMarks(sourceBlock, parsedBlock),
                };
            }
        }
    }

    private static List<ManuscriptInline> TransferInlineMarks(
        ManuscriptBlock source,
        ManuscriptBlock parsed)
    {
        var sourceText = Text(source);
        var updatedText = Text(parsed);
        var sourceMarks = ExpandMarks(source, sourceText.Length);
        var updatedMarks = new IReadOnlyList<ManuscriptMark>?[updatedText.Length];
        foreach (var (sourceIndex, updatedIndex) in LongestCommonCharacterSubsequence(sourceText, updatedText))
            updatedMarks[updatedIndex] = sourceMarks[sourceIndex];

        for (var index = 0; index < updatedMarks.Length;)
        {
            if (updatedMarks[index] is not null)
            {
                index++;
                continue;
            }

            var start = index;
            while (index < updatedMarks.Length && updatedMarks[index] is null)
                index++;
            var left = start > 0 ? updatedMarks[start - 1] : null;
            var right = index < updatedMarks.Length ? updatedMarks[index] : null;
            IReadOnlyList<ManuscriptMark>? inherited = null;
            if (left is not null && right is not null && MarksEqual(left, right))
                inherited = left;
            else if (left is not null && right is null)
                inherited = left;
            else if (left is null && right is not null)
                inherited = right;
            if (inherited is null)
                continue;
            for (var fill = start; fill < index; fill++)
                updatedMarks[fill] = inherited;
        }

        var result = new List<ManuscriptInline>();
        for (var index = 0; index < updatedText.Length;)
        {
            var marks = updatedMarks[index] ?? [];
            var end = index + 1;
            while (end < updatedText.Length && MarksEqual(marks, updatedMarks[end] ?? []))
                end++;
            result.Add(new ManuscriptInline
            {
                Text = updatedText[index..end],
                Marks = marks.Select(mark => mark with { }).ToList(),
            });
            index = end;
        }

        return result;
    }

    private static IReadOnlyList<ManuscriptMark>[] ExpandMarks(
        ManuscriptBlock source,
        int length)
    {
        var marks = new IReadOnlyList<ManuscriptMark>[length];
        var cursor = 0;
        foreach (var inline in source.Content)
        {
            var cloned = inline.Marks.Select(mark => mark with { }).ToList();
            for (var offset = 0; offset < inline.Text.Length; offset++)
                marks[cursor++] = cloned;
        }
        return marks;
    }

    private static bool MarksEqual(
        IReadOnlyList<ManuscriptMark> left,
        IReadOnlyList<ManuscriptMark> right) =>
        left.Count == right.Count
        && left.Zip(right).All(pair => pair.First == pair.Second);

    private static IReadOnlyList<(int SourceIndex, int UpdatedIndex)> LongestCommonCharacterSubsequence(
        string source,
        string updated)
    {
        if ((long)source.Length * updated.Length > 4_000_000)
            return CommonCharacterEdges(source, updated);

        var lengths = new int[source.Length + 1, updated.Length + 1];
        for (var sourceIndex = source.Length - 1; sourceIndex >= 0; sourceIndex--)
        {
            for (var updatedIndex = updated.Length - 1; updatedIndex >= 0; updatedIndex--)
            {
                lengths[sourceIndex, updatedIndex] = source[sourceIndex] == updated[updatedIndex]
                    ? lengths[sourceIndex + 1, updatedIndex + 1] + 1
                    : Math.Max(lengths[sourceIndex + 1, updatedIndex], lengths[sourceIndex, updatedIndex + 1]);
            }
        }

        var matches = new List<(int SourceIndex, int UpdatedIndex)>();
        var sourceCursor = 0;
        var updatedCursor = 0;
        while (sourceCursor < source.Length && updatedCursor < updated.Length)
        {
            if (source[sourceCursor] == updated[updatedCursor])
            {
                matches.Add((sourceCursor++, updatedCursor++));
            }
            else if (lengths[sourceCursor + 1, updatedCursor] >= lengths[sourceCursor, updatedCursor + 1])
            {
                sourceCursor++;
            }
            else
            {
                updatedCursor++;
            }
        }
        return matches;
    }

    private static IReadOnlyList<(int SourceIndex, int UpdatedIndex)> CommonCharacterEdges(
        string source,
        string updated)
    {
        var matches = new List<(int SourceIndex, int UpdatedIndex)>();
        var prefix = 0;
        while (prefix < source.Length
            && prefix < updated.Length
            && source[prefix] == updated[prefix])
        {
            matches.Add((prefix, prefix));
            prefix++;
        }

        var sourceSuffix = source.Length - 1;
        var updatedSuffix = updated.Length - 1;
        var suffix = new List<(int SourceIndex, int UpdatedIndex)>();
        while (sourceSuffix >= prefix
            && updatedSuffix >= prefix
            && source[sourceSuffix] == updated[updatedSuffix])
        {
            suffix.Add((sourceSuffix--, updatedSuffix--));
        }
        suffix.Reverse();
        matches.AddRange(suffix);
        return matches;
    }

    private static IReadOnlyList<(int SourceIndex, int ParsedIndex)> LongestCommonSubsequence(
        IReadOnlyList<string> source,
        IReadOnlyList<string> parsed)
    {
        var lengths = new int[source.Count + 1, parsed.Count + 1];
        for (var sourceIndex = source.Count - 1; sourceIndex >= 0; sourceIndex--)
        {
            for (var parsedIndex = parsed.Count - 1; parsedIndex >= 0; parsedIndex--)
            {
                lengths[sourceIndex, parsedIndex] = string.Equals(
                    source[sourceIndex],
                    parsed[parsedIndex],
                    StringComparison.Ordinal)
                    ? lengths[sourceIndex + 1, parsedIndex + 1] + 1
                    : Math.Max(lengths[sourceIndex + 1, parsedIndex], lengths[sourceIndex, parsedIndex + 1]);
            }
        }

        var matches = new List<(int SourceIndex, int ParsedIndex)>();
        var sourceCursor = 0;
        var parsedCursor = 0;
        while (sourceCursor < source.Count && parsedCursor < parsed.Count)
        {
            if (string.Equals(source[sourceCursor], parsed[parsedCursor], StringComparison.Ordinal))
            {
                matches.Add((sourceCursor++, parsedCursor++));
            }
            else if (lengths[sourceCursor + 1, parsedCursor] >= lengths[sourceCursor, parsedCursor + 1])
            {
                sourceCursor++;
            }
            else
            {
                parsedCursor++;
            }
        }

        return matches;
    }

    [GeneratedRegex(@"\n[ \t]*\n(?:[ \t]*\n)*", RegexOptions.CultureInvariant)]
    private static partial Regex BlankLineRegex();

    [GeneratedRegex(@"(?<=\n)(?=[ \t]*\r?\n)", RegexOptions.CultureInvariant)]
    private static partial Regex HardBreakBoundary();

    [GeneratedRegex(@"\n[ \t]*\n(?:[ \t]*\n)*", RegexOptions.CultureInvariant)]
    private static partial Regex BlankRunRegex();

    [GeneratedRegex(@"^[A-Za-z]{2,8}(?:-[A-Za-z0-9]{1,8})*$", RegexOptions.CultureInvariant)]
    private static partial Regex LanguageTagRegex();

    [GeneratedRegex(@"^#[A-Za-z0-9][A-Za-z0-9._~:%-]*$", RegexOptions.CultureInvariant)]
    private static partial Regex FragmentLinkRegex();
}
