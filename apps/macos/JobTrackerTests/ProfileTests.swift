import XCTest
@testable import JobTracker

final class ProfileApplicationFieldsTests: XCTestCase {
    private func object(_ json: String) throws -> [String: Any] {
        try XCTUnwrap(JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])
    }

    func testEmptyOrMalformedJsonGivesBlankFields() {
        for json in ["", "{}", "not json", "[1, 2]", "null"] {
            let fields = ProfileApplicationFields(json: json)
            XCTAssertEqual(ProfileApplicationFields.keys.map { fields[$0] }, Array(repeating: "", count: 11), json)
        }
    }

    func testKeysMatchDjangoApplicationFields() {
        XCTAssertEqual(ProfileApplicationFields.keys, [
            "first_name", "last_name", "email", "phone", "city", "country", "linkedin", "github", "website",
            "current_company", "current_title",
        ])
    }

    func testRoundTripWritesEveryKnownKeyAsStringAndKeepsUnknownKeys() throws {
        let stored = #"{"first_name": "Ada", "email": "ada@example.com", "phone": 4930123456, "pronouns": "she/her"}"#
        var fields = ProfileApplicationFields(json: stored)
        XCTAssertEqual(fields["first_name"], "Ada")
        XCTAssertEqual(fields["phone"], "4930123456", "numbers become text, never locale-grouped")
        XCTAssertEqual(fields["city"], "")

        fields["city"] = "  Berlin \n"
        fields["unknown"] = "ignored"
        let json = fields.json()
        let decoded = try object(json)
        XCTAssertEqual(Set(decoded.keys), Set(ProfileApplicationFields.keys + ["pronouns"]))
        for key in ProfileApplicationFields.keys {
            XCTAssertTrue(decoded[key] is String, key)
        }
        XCTAssertEqual(decoded["city"] as? String, "Berlin")
        XCTAssertEqual(decoded["phone"] as? String, "4930123456")
        XCTAssertEqual(decoded["pronouns"] as? String, "she/her")
        XCTAssertNil(decoded["unknown"])

        // Reading back what was written gives the same fields, and the same JSON again.
        let reread = ProfileApplicationFields(json: json)
        XCTAssertEqual(reread, ProfileApplicationFields(json: reread.json()))
        XCTAssertEqual(reread.json(), json)
        XCTAssertTrue(reread.isEquivalent(to: fields))
    }

    func testJsonIsStableAndUnescaped() {
        var fields = ProfileApplicationFields()
        fields["linkedin"] = "https://www.linkedin.com/in/ada"
        let json = fields.json()
        XCTAssertTrue(json.contains(#""linkedin":"https://www.linkedin.com/in/ada""#), json)
        XCTAssertEqual(json, ProfileApplicationFields(json: json).json())
    }

    func testWhitespaceOnlyEditsAreNotChanges() {
        let saved = ProfileApplicationFields(json: #"{"email": "ada@example.com"}"#)
        var draft = saved
        draft["email"] = "ada@example.com  "
        XCTAssertTrue(draft.isEquivalent(to: saved))
        draft["email"] = "grace@example.com"
        XCTAssertFalse(draft.isEquivalent(to: saved))
    }
}

final class FilterChipListTests: XCTestCase {
    func testAddTrimsAndRejectsBlankAndDuplicates() {
        var list = FilterChipList()
        XCTAssertTrue(list.add("  engineer "))
        XCTAssertFalse(list.add(""))
        XCTAssertFalse(list.add("   "))
        XCTAssertFalse(list.add("Engineer"), "duplicates are case-insensitive")
        XCTAssertTrue(list.add("developer"))
        XCTAssertEqual(list.items, ["engineer", "developer"])
    }

    func testAddAllSplitsOnCommas() {
        var list = FilterChipList(["London"])
        XCTAssertTrue(list.addAll("Remote, london ,  Berlin,,"))
        XCTAssertEqual(list.items, ["London", "Remote", "Berlin"])
        XCTAssertFalse(list.addAll(" , "))
    }

    func testRemoveKeepsOrder() {
        var list = FilterChipList(["a", "b", "c"])
        XCTAssertTrue(list.remove("B"))
        XCTAssertFalse(list.remove("zzz"))
        XCTAssertEqual(list.items, ["a", "c"])
    }

    func testInitNormalisesStoredLists() {
        XCTAssertEqual(FilterChipList([" Remote", "remote", "", "EU "]).items, ["Remote", "EU"])
    }
}

final class ProfileJSONTests: XCTestCase {
    func testParsesStructuredProfileAndFormatsNumbersWithoutGrouping() throws {
        guard case let .object(object)? = ProfileJSON.parse(Fixtures.structuredProfileJson) else {
            return XCTFail("not an object")
        }
        XCTAssertEqual(object["years_experience"], .int(8))
        XCTAssertEqual(ProfileJSON.int(12000).displayText, "12000")
        XCTAssertEqual(ProfileJSON.double(12000).displayText, "12000")
        XCTAssertEqual(ProfileJSON.double(1.5).displayText, "1.5")
        XCTAssertEqual(ProfileJSON.bool(true), ProfileJSON.parse("true"))
        let keys = StructuredProfileOrder.sorted(object).map(\.key)
        XCTAssertEqual(Array(keys.prefix(3)), ["name", "headline", "location"])
        XCTAssertNil(ProfileJSON.parse(""))
    }

    func testVersionNoticeMentionsVersionAndMatch() {
        let text = ProfileNotice.versionChanged(what: "Preferences", version: 1234)
        XCTAssertTrue(text.contains("v1234"))
        XCTAssertTrue(text.contains("/match"))
    }
}
