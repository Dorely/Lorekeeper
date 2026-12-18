using System.Globalization;
using Lorekeeper.Manuscripts;
using Lorekeeper.Models;

namespace Lorekeeper.Tests.ManuscriptProfile;

// Only the normalized syntax emitted by this experiment is accepted.
// The prototype has no browser cascade, filesystem access or resource resolution.
internal sealed class ProfileCss
{
    private readonly SortedDictionary<string, string> _rules = new(StringComparer.Ordinal);
    private readonly Dictionary<(string Prefix, string Text), string> _shared = [];
    private static readonly CultureInfo Invariant = CultureInfo.InvariantCulture;

    public string Serialize() => string.Join('\n', _rules.Select(pair => $".{pair.Key}{{{pair.Value}}}"));

    public static ProfileCss Parse(string css)
    {
        var result = new ProfileCss();
        if (css.Length == 0) return result;
        foreach (var line in css.Split('\n'))
        {
            int split = line.IndexOf('{');
            if (!line.StartsWith('.') || split < 4 || !line.EndsWith('}')
                || !ManuscriptSemanticRoles.IsValid(line[3..split])
                || !result._rules.TryAdd(line[1..split], line[(split + 1)..^1]))
                throw new InvalidDataException("Invalid or duplicate profile CSS rule.");
        }
        return result;
    }

    private static string Selector(ManuscriptStyleKind kind, string role) =>
        (kind == ManuscriptStyleKind.Paragraph ? "p-" : "c-") + role;

    public void AddStyle(ManuscriptStyleView style)
    {
        var value = style.Definition;
        var rule = TextRule(value.FontFamilyKey, value.FontSizePoints, value.FontWeight, value.Italic,
            value.SmallCaps, value.LineHeight, value.TextAlign switch
            {
                "left" => "start", "right" => "end", _ => value.TextAlign,
            }, value.LeftIndentEm, value.RightIndentEm, value.FirstLineIndentEm,
            value.SpaceBeforePoints, value.SpaceAfterPoints, value.KeepWithNext, value.StartOnNewPage);
        _rules.Add(Selector(style.Kind, style.SemanticRole), rule);
    }

    public string Direct(ParagraphPresentation value) =>
        Intern("d-", TextRule(value.FontFamilyKey, value.FontSizePoints, value.FontWeight, value.Italic,
            value.SmallCaps, value.LineHeight, value.Alignment?.ToString().ToLowerInvariant(),
            value.LeftIndentEm, value.RightIndentEm, value.FirstLineIndentEm, value.SpacingBeforePoints,
            value.SpacingAfterPoints, value.KeepWithNext, value.StartOnNewPage));

    private string Intern(string prefix, string declarations)
    {
        if (_shared.TryGetValue((prefix, declarations), out var key)) return key;
        key = prefix + "r" + _shared.Count.ToString(Invariant);
        _shared.Add((prefix, declarations), key);
        _rules.Add(key, declarations);
        return key;
    }

    private static string? Number(double? value, string unit = "") =>
        value.HasValue ? value.Value.ToString("R", Invariant) + unit : null;

    private static string? Toggle(bool? flag, string on, string off) =>
        flag.HasValue ? flag.Value ? on : off : null;

    private static string TextRule(string? font, double? size, int? weight, bool? italic, bool? caps,
        double? height, string? align, double? left, double? right, double? indent,
        double? before, double? after, bool? keep, bool? page) =>
        Declarations(
            ("font-family", font is null ? null : $"\"{font}\""),
            ("font-size", Number(size, "pt")), ("font-weight", Number(weight)),
            ("font-style", Toggle(italic, "italic", "normal")),
            ("font-variant-caps", Toggle(caps, "small-caps", "normal")),
            ("line-height", Number(height)), ("text-align", align),
            ("margin-left", Number(left, "em")), ("margin-right", Number(right, "em")),
            ("text-indent", Number(indent, "em")), ("margin-top", Number(before, "pt")),
            ("margin-bottom", Number(after, "pt")), ("break-after", Toggle(keep, "avoid", "auto")),
            ("break-before", Toggle(page, "page", "auto")));

    private static string Declarations(params (string Key, string? Value)[] entries) =>
        string.Concat(entries.Where(pair => pair.Value != null).Select(pair => $"{pair.Key}:{pair.Value};"));

    public string Frame(FigurePresentation frame) =>
        Intern("f-", Declarations(
            ("--lk-placement", System.Text.Json.JsonNamingPolicy.KebabCaseLower.ConvertName(frame.Placement.ToString())),
            ("width", Number(frame.WidthPercent, "%")),
            ("--lk-align", frame.Alignment.ToString().ToLowerInvariant()),
            ("--lk-wrap", frame.TextWrap.ToString().ToLowerInvariant()),
            ("object-fit", frame.Fit == FigureImageFit.Stretch ? "fill" : frame.Fit.ToString().ToLowerInvariant()),
            ("object-position", Number(frame.CropXPercent, "%") + " " + Number(frame.CropYPercent, "%")),
            ("margin-top", Number(frame.SpacingBeforePoints, "pt")),
            ("margin-bottom", Number(frame.SpacingAfterPoints, "pt")),
            ("break-before", Toggle(frame.StartOnNewPage, "page", "auto")),
            ("--lk-keep-caption", Toggle(frame.KeepWithCaption, "true", "false")),
            ("--lk-caption", frame.CaptionPlacement.ToString().ToLowerInvariant())));

    private Dictionary<string, string> Read(string key)
    {
        if (!_rules.TryGetValue(key, out var body)) throw new InvalidDataException($"Missing CSS rule {key}.");
        var result = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var declaration in body.Split(';', StringSplitOptions.RemoveEmptyEntries))
        {
            int colon = declaration.IndexOf(':');
            if (colon < 1 || !result.TryAdd(declaration[..colon], declaration[(colon + 1)..]))
                throw new InvalidDataException($"Invalid declaration in {key}.");
        }
        return result;
    }

    private static double ParseNumber(string text, string unit = "")
    {
        if (!text.EndsWith(unit, StringComparison.Ordinal)
            || !double.TryParse(text.AsSpan(0, text.Length - unit.Length), NumberStyles.Float, Invariant, out double number)
            || !double.IsFinite(number))
            throw new InvalidDataException($"Expected a finite CSS number with unit '{unit}'.");
        return number;
    }

    public ParagraphPresentation ReadDirect(string key)
    {
        var rule = Read(key);
        double? Value(string name, string unit = "") =>
            rule.TryGetValue(name, out var s) ? ParseNumber(s, unit) : null;
        bool? Switch(string name, string on) => rule.TryGetValue(name, out var s) ? s == on : null;
        return new()
        {
            FontFamilyKey = rule.GetValueOrDefault("font-family")?.Trim('"'),
            FontSizePoints = Value("font-size", "pt"), FontWeight = (int?)Value("font-weight"),
            Italic = Switch("font-style", "italic"), SmallCaps = Switch("font-variant-caps", "small-caps"),
            LineHeight = Value("line-height"),
            Alignment = rule.TryGetValue("text-align", out var align) ? Enum.Parse<ParagraphAlignment>(align, true) : null,
            LeftIndentEm = Value("margin-left", "em"), RightIndentEm = Value("margin-right", "em"),
            FirstLineIndentEm = Value("text-indent", "em"),
            SpacingBeforePoints = Value("margin-top", "pt"), SpacingAfterPoints = Value("margin-bottom", "pt"),
            KeepWithNext = Switch("break-after", "avoid"), StartOnNewPage = Switch("break-before", "page"),
        };
    }

    public ManuscriptStyleProperties ReadStyle(ManuscriptStyleKind kind, string role)
    {
        var p = ReadDirect(Selector(kind, role));
        return new(p.FontFamilyKey, p.FontSizePoints, p.FontWeight, p.Italic, p.SmallCaps, p.LineHeight,
            p.SpacingBeforePoints, p.SpacingAfterPoints, p.KeepWithNext,
            p.Alignment switch
            {
                ParagraphAlignment.Start => "left", ParagraphAlignment.End => "right",
                _ => p.Alignment?.ToString().ToLowerInvariant(),
            }, p.LeftIndentEm, p.RightIndentEm, p.FirstLineIndentEm, p.StartOnNewPage);
    }

    public FigurePresentation ReadFrame(string key)
    {
        var rule = Read(key);
        var crop = rule["object-position"].Split(' ');
        return new()
        {
            Placement = Enum.Parse<FigurePlacementIntent>(rule["--lk-placement"].Replace("-", ""), true),
            WidthPercent = ParseNumber(rule["width"], "%"),
            Alignment = Enum.Parse<FigureAlignment>(rule["--lk-align"], true),
            TextWrap = Enum.Parse<FigureTextWrap>(rule["--lk-wrap"], true),
            Fit = rule["object-fit"] == "fill" ? FigureImageFit.Stretch : Enum.Parse<FigureImageFit>(rule["object-fit"], true),
            CropXPercent = ParseNumber(crop[0], "%"), CropYPercent = ParseNumber(crop[1], "%"),
            SpacingBeforePoints = ParseNumber(rule["margin-top"], "pt"),
            SpacingAfterPoints = ParseNumber(rule["margin-bottom"], "pt"),
            StartOnNewPage = rule["break-before"] == "page", KeepWithCaption = rule["--lk-keep-caption"] == "true",
            CaptionPlacement = Enum.Parse<FigureCaptionPlacement>(rule["--lk-caption"], true),
        };
    }
}
