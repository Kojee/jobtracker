import Testing
@testable import JobTracker

struct PassReasonTests {
    @Test func picksAreAddedInTheirOwnOrderAndRemoved() {
        var text = PassReason.toggling("Salary", in: "")
        #expect(text == "Salary")
        text = PassReason.toggling("Location", in: text)
        #expect(text == "Location, Salary")
        text = PassReason.toggling("Salary", in: text)
        #expect(text == "Location")
        #expect(PassReason.toggling("Location", in: text) == "")
    }

    @Test func detailTypedByTheUserIsKept() {
        #expect(PassReason.toggling("Location", in: "France-only remote") == "Location: France-only remote")
        #expect(PassReason.toggling("Company", in: "Location: France-only remote")
            == "Location, Company: France-only remote")
        #expect(PassReason.toggling("Location", in: "Location: France-only remote") == "France-only remote")
        #expect(PassReason.picks(in: "Location, Company: France-only remote") == ["Location", "Company"])
        #expect(PassReason.picks(in: "Too far away") == [])
    }
}
