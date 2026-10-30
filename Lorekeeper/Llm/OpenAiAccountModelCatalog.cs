using System.Text.Json;
using System.Text.Json.Serialization;
using Lorekeeper.Models;

namespace Lorekeeper.Llm;

public sealed record OpenAiAccountModelCatalogEntry(
    string ModelId,
    string DisplayName,
    bool IsPreferred,
    LlmReasoningEffort DefaultEffort,
    IReadOnlyList<LlmReasoningEffort> SupportedEfforts,
    LlmModelCapabilities Capabilities,
    int UsableInputBudgetTokens);

/// <summary>
/// Account-reported metadata persisted for every account-listed row the account
/// reports at a refresh. It never contains credentials.
/// </summary>
public sealed record OpenAiAccountDiscoveredModelMetadata(
    IReadOnlyList<LlmReasoningEffort> SupportedEfforts,
    LlmReasoningEffort? DefaultEffort,
    LlmModelCapabilities Capabilities,
    int? UsableInputBudgetTokens,
    int Priority);

public static class OpenAiAccountModelCatalog
{
    public const int SchemaVersion = 3;
    public const string Source = "https://learn.chatgpt.com/docs/models";
    public const int UsableInputBudgetTokens = 272_000;
    public static readonly DateOnly ValidationDate = new(2026, 9, 29);
    public const string DiscoverySource = "chatgpt-account-model-list";

    private static readonly JsonSerializerOptions MetadataJsonOptions = new()
    {
        Converters = { new JsonStringEnumConverter() },
    };

    private static readonly IReadOnlyList<LlmReasoningEffort> SupportedEfforts =
    [
        LlmReasoningEffort.Low,
        LlmReasoningEffort.Medium,
        LlmReasoningEffort.High,
        LlmReasoningEffort.ExtraHigh,
        LlmReasoningEffort.Maximum,
    ];

    public static readonly IReadOnlyList<OpenAiAccountModelCatalogEntry> Entries =
    [
        Entry("gpt-6.1-sol", "6.1 Sol", true, LlmReasoningEffort.Medium),
        Entry("gpt-6-astra", "Astra", false, LlmReasoningEffort.Medium),
        Entry("gpt-6-sol", "6 Sol", false, LlmReasoningEffort.Medium),
        Entry("gpt-6-luna", "6 Luna", false, LlmReasoningEffort.Medium),
        Entry("gpt-5.6-sol", "5.6 Sol", false, LlmReasoningEffort.Low),
        Entry("gpt-5.6-terra", "Terra", false, LlmReasoningEffort.Medium),
        Entry("gpt-5.6-luna", "5.6 Luna", false, LlmReasoningEffort.Medium),
    ];

    public static OpenAiAccountModelCatalogEntry Preferred =>
        Entries.Single(entry => entry.IsPreferred);

    public static OpenAiAccountModelCatalogEntry? Find(string? modelId) =>
        Entries.FirstOrDefault(entry => string.Equals(entry.ModelId, modelId, StringComparison.Ordinal));

    public static string ProviderName(int accountId, string modelId) =>
        $"openai-account-{accountId}-{modelId}";

    /// <summary>
    /// Resolves an account row's metadata. Account-reported values from the last
    /// successful refresh are authoritative; bundled catalog values fill in what
    /// the account did not report and stand in until the first refresh.
    /// </summary>
    public static LlmProviderResolvedMetadata Resolve(LlmProvider provider)
    {
        var entry = CatalogEntryFor(provider);
        var discovered = AccountMetadataFor(provider);
        if (provider.OpenAiAccountId is int accountId && (entry is not null || discovered is not null))
        {
            return new LlmProviderResolvedMetadata(
                accountId,
                provider.ModelOrigin,
                SupportedEffortsFor(entry, discovered),
                discovered?.Capabilities ?? entry!.Capabilities,
                provider.MaxInputTokens ?? discovered?.UsableInputBudgetTokens ?? entry?.UsableInputBudgetTokens,
                provider.ReasoningEffort ?? discovered?.DefaultEffort ?? entry?.DefaultEffort,
                entry is null ? null : SchemaVersion,
                discovered is null ? Source : DiscoverySource,
                discovered is null
                    ? ValidationDate
                    : provider.AccountAvailabilityCheckedAt is { } checkedAt ? DateOnly.FromDateTime(checkedAt) : null);
        }

        return new LlmProviderResolvedMetadata(
            provider.OpenAiAccountId,
            provider.ModelOrigin,
            [],
            LlmModelCapabilities.None,
            provider.MaxInputTokens,
            provider.ReasoningEffort,
            null,
            null,
            null);
    }

    /// <summary>True when the account itself reported this row's metadata at a refresh.</summary>
    public static bool HasAccountMetadata(LlmProvider provider) =>
        AccountMetadataFor(provider) is not null;

    /// <summary>The input budget an account row uses when it has no explicit override.</summary>
    public static int? DefaultInputBudget(LlmProvider provider) =>
        AccountMetadataFor(provider)?.UsableInputBudgetTokens ?? CatalogEntryFor(provider)?.UsableInputBudgetTokens;

    /// <summary>The thinking effort an account row uses when it has no explicit override.</summary>
    public static LlmReasoningEffort? DefaultEffort(LlmProvider provider) =>
        AccountMetadataFor(provider)?.DefaultEffort ?? CatalogEntryFor(provider)?.DefaultEffort;

    public static bool IsAccountListed(LlmProvider provider) =>
        provider.ModelOrigin is LlmModelOrigin.BundledCatalog or LlmModelOrigin.AccountDiscovered;

    /// <summary>
    /// The best usable account model: the catalog's preferred model when the
    /// account offers it, then the account's own ordering, then catalog order.
    /// </summary>
    public static LlmProvider? BestAvailable(
        IEnumerable<LlmProvider> accountModels,
        IReadOnlyDictionary<string, int>? listedPriorities = null) =>
        accountModels
            .Where(IsAccountListed)
            .Where(row => row.AccountAvailability == LlmAccountModelAvailability.Available)
            .Where(row => TryValidateEffort(row, out _))
            .Where(row => Resolve(row).Capabilities.HasFlag(LlmModelCapabilities.TextInput))
            .OrderByDescending(row => row.ModelOrigin == LlmModelOrigin.BundledCatalog
                && Find(row.ModelId)?.IsPreferred == true)
            .ThenBy(row => listedPriorities is not null && listedPriorities.TryGetValue(row.ModelId, out var priority)
                ? priority
                : ReadDiscoveredMetadata(row)?.Priority ?? int.MaxValue)
            .ThenBy(row => CatalogIndex(row.ModelId))
            .ThenBy(row => row.Id)
            .FirstOrDefault();

    private static int CatalogIndex(string modelId)
    {
        for (var index = 0; index < Entries.Count; index++)
        {
            if (string.Equals(Entries[index].ModelId, modelId, StringComparison.Ordinal))
                return index;
        }

        return int.MaxValue;
    }

    public static string SerializeDiscoveredMetadata(OpenAiAccountDiscoveredModelMetadata metadata) =>
        JsonSerializer.Serialize(metadata, MetadataJsonOptions);

    public static OpenAiAccountDiscoveredModelMetadata? ReadDiscoveredMetadata(LlmProvider provider)
    {
        if (string.IsNullOrWhiteSpace(provider.AccountModelMetadataJson))
            return null;

        try
        {
            return JsonSerializer.Deserialize<OpenAiAccountDiscoveredModelMetadata>(provider.AccountModelMetadataJson, MetadataJsonOptions);
        }
        catch (JsonException)
        {
            return null;
        }
    }

    public static bool TryValidateEffort(LlmProvider provider, out string? error)
    {
        error = null;
        if (!IsAccountListed(provider))
            return true;

        var entry = CatalogEntryFor(provider);
        if (provider.ModelOrigin == LlmModelOrigin.BundledCatalog && entry is null)
        {
            error = $"Catalog model '{provider.ModelId}' is not part of catalog schema {SchemaVersion}.";
            return false;
        }

        var discovered = AccountMetadataFor(provider);
        var supported = SupportedEffortsFor(entry, discovered);
        if (provider.ReasoningEffort is not { } effort || supported.Count == 0 || supported.Contains(effort))
            return true;

        var name = entry?.DisplayName ?? provider.DisplayName ?? provider.ModelId;
        var fallback = discovered is null ? "the catalog default" : "the account default";
        error = $"{name} does not support the saved {EffortLabel(effort)} thinking effort on this account. Choose {string.Join(", ", supported.Select(EffortLabel))}, or {fallback}.";
        return false;
    }

    private static OpenAiAccountModelCatalogEntry? CatalogEntryFor(LlmProvider provider) =>
        provider.ModelOrigin == LlmModelOrigin.BundledCatalog ? Find(provider.ModelId) : null;

    private static OpenAiAccountDiscoveredModelMetadata? AccountMetadataFor(LlmProvider provider) =>
        IsAccountListed(provider) ? ReadDiscoveredMetadata(provider) : null;

    private static IReadOnlyList<LlmReasoningEffort> SupportedEffortsFor(
        OpenAiAccountModelCatalogEntry? entry,
        OpenAiAccountDiscoveredModelMetadata? discovered) =>
        discovered is { SupportedEfforts.Count: > 0 }
            ? discovered.SupportedEfforts
            : entry?.SupportedEfforts ?? [];

    private static string EffortLabel(LlmReasoningEffort effort) => effort switch
    {
        LlmReasoningEffort.ExtraHigh => "Extra high",
        _ => effort.ToString(),
    };

    private static OpenAiAccountModelCatalogEntry Entry(
        string modelId,
        string displayName,
        bool isPreferred,
        LlmReasoningEffort defaultEffort) =>
        new(
            modelId,
            displayName,
            isPreferred,
            defaultEffort,
            SupportedEfforts,
            LlmModelCapabilities.TextInput | LlmModelCapabilities.ImageInput,
            UsableInputBudgetTokens);
}
