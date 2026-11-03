import Foundation

/// `ProfileRow.applicationFieldsJson`: the contact details the extension types into application forms.
/// Saved as a JSON object of strings with every known key; keys this app does not know are kept as they were.
struct ProfileApplicationFields: Equatable {
    struct Field: Identifiable, Equatable {
        let key: String
        let label: String
        var id: String { key }
    }

    /// Same keys and order as Django's `services.APPLICATION_FIELDS`.
    static let fields: [Field] = [
        Field(key: "first_name", label: "First name"),
        Field(key: "last_name", label: "Last name"),
        Field(key: "email", label: "Email"),
        Field(key: "phone", label: "Phone"),
        Field(key: "city", label: "City"),
        Field(key: "country", label: "Country"),
        Field(key: "linkedin", label: "LinkedIn URL"),
        Field(key: "github", label: "GitHub URL"),
        Field(key: "website", label: "Website / portfolio"),
        Field(key: "current_company", label: "Current company"),
        Field(key: "current_title", label: "Current title"),
    ]

    static var keys: [String] { fields.map(\.key) }

    /// Values of the known keys ("" when unset).
    private(set) var values: [String: String]
    /// Other keys found in the stored JSON, written back unchanged.
    private(set) var extras: [String: ProfileJSON]

    init(values: [String: String] = [:], extras: [String: ProfileJSON] = [:]) {
        self.values = Dictionary(uniqueKeysWithValues: Self.keys.map { ($0, values[$0] ?? "") })
        self.extras = extras.filter { !Self.keys.contains($0.key) }
    }

    /// Lenient: empty, malformed or non-object JSON gives empty fields. Numbers stored for a known key become text.
    init(json: String) {
        guard case let .object(object)? = ProfileJSON.parse(json) else {
            self.init()
            return
        }
        var values: [String: String] = [:]
        var extras: [String: ProfileJSON] = [:]
        for (key, value) in object {
            if Self.keys.contains(key) {
                values[key] = value == .null ? "" : value.displayText
            } else {
                extras[key] = value
            }
        }
        self.init(values: values, extras: extras)
    }

    subscript(key: String) -> String {
        get { values[key] ?? "" }
        set {
            guard Self.keys.contains(key) else { return }
            values[key] = newValue
        }
    }

    /// The JSON for `ProfilePatch.applicationFieldsJson`: sorted keys, values trimmed.
    func json() -> String {
        var object = extras
        for key in Self.keys {
            object[key] = .string(self[key].trimmingCharacters(in: .whitespacesAndNewlines))
        }
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        guard let data = try? encoder.encode(ProfileJSON.object(object)) else { return "{}" }
        return String(decoding: data, as: UTF8.self)
    }

    /// Same content once trimmed (what a save would store).
    func isEquivalent(to other: ProfileApplicationFields) -> Bool { json() == other.json() }
}
