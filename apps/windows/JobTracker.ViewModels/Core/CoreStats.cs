using System.Text.Json;
using System.Text.Json.Serialization;

namespace JobTracker;

/// <summary>Decoded <c>Core.StatsJson()</c> (<c>types::mcp::StatusOutput</c>): the counters behind the sidebar badges.</summary>
public sealed record CoreStats
{
    public sealed record LastScanInfo
    {
        public long Id { get; init; }
        public string StartedAt { get; init; } = "";
        public string? FinishedAt { get; init; }
    }

    public int Companies { get; init; }
    public int CompaniesUnscrapable { get; init; }
    public int CompaniesUntested { get; init; }
    public int CompaniesMissingUrl { get; init; }
    public int PositionsOpen { get; init; }
    public int PositionsNew { get; init; }
    public int PositionsUnscored { get; init; }
    public int PositionsSkillsPending { get; init; }
    /// <summary>Prepared and still new/looking: the Apply queue length.</summary>
    public int PositionsReady { get; init; }
    public int PositionsReadyClosed { get; init; }
    public int PositionsStaleScore { get; init; }
    public int CapturesPending { get; init; }
    public int SnapshotsNeedingReview { get; init; }
    public bool ProfileNeedsExtraction { get; init; }
    /// <summary>Status string to count, over all positions.</summary>
    public Dictionary<string, int> ByStatus { get; init; } = [];
    public LastScanInfo? LastScan { get; init; }

    [JsonIgnore]
    public int PositionsTotal => ByStatus.Values.Sum();

    /// <summary>Snake-case JSON, as the core writes it. Shared by every decoder of core JSON in the app.</summary>
    public static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.SnakeCaseLower,
        DictionaryKeyPolicy = null,
    };

    public static CoreStats Decode(string json)
    {
        try
        {
            return JsonSerializer.Deserialize<CoreStats>(json, JsonOptions)
                ?? throw new JsonException("the status was null");
        }
        catch (JsonException e)
        {
            throw new AppError(AppErrorKind.Failed, $"Could not read the core status: {e.Message}", e);
        }
    }

    public string Encode() => JsonSerializer.Serialize(this, JsonOptions);
}
