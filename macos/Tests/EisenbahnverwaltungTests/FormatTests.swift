import Foundation
import Testing

@testable import Eisenbahnverwaltung

@Suite struct NumberTests {
    @Test(arguments: [
        ("249,90", 249.9), ("1.249,90", 1249.9), ("1249.90", 1249.9), ("1.000.000", 1_000_000), (" 12 ", 12),
        ("-3,5", -3.5), ("1.250", 1250), ("12.500", 12500), ("0.125", 0.125), ("45.5", 45.5), ("1,249.90", 1249.9),
        ("24,90 €", 24.9), ("€ 1.250", 1250), ("12 Euro", 12), ("249,-", 249), ("1 250,00", 1250),
    ])
    func readsNumbersAsTheyAreMeant(input: String, expected: Double) {
        #expect(Numbers.parse(input) == .value(expected))
    }

    @Test(arguments: ["abc", "12 DM", "nan", "inf", "0x10", "1e5", "1,2,3", "--1"])
    func rejectsWhatIsNoNumber(input: String) {
        #expect(Numbers.parse(input) == .invalid)
    }

    @Test func emptyIsNotZero() { #expect(Numbers.parse("  ") == .empty) }
}

@Suite struct DateTests {
    @Test func readsTheUsualNotations() {
        #expect(Dates.isoFromInput("1.3.2024") == "2024-03-01")
        #expect(Dates.isoFromInput("01/03/2024") == "2024-03-01")
        #expect(Dates.isoFromInput("29.02.2024") == "2024-02-29")
        #expect(Dates.isoFromInput("1.3.24") == "2024-03-01")
        #expect(Dates.isoFromInput("1.3.98") == "1998-03-01")
    }

    @Test(arguments: ["31.02.2024", "Frühjahr 1998", "2024", ""])
    func rejectsWhatIsNoDate(input: String) { #expect(Dates.isoFromInput(input) == nil) }

    @Test func aDayThatDoesNotExistIsNoticed() {
        #expect(Dates.isImpossible("31.02.2024"))
        #expect(Dates.isImpossible("1.13.2024"))
        for text in ["28.02.2024", "Frühjahr 1998", "1998", "", "03.2024", "1.3.98"] {
            #expect(!Dates.isImpossible(text), "\(text)")
        }
    }

    @Test func isoSurvivesTheRoundTrip() throws {
        let date = try #require(Dates.parseISO("2026-01-31"))
        #expect(Dates.iso(date) == "2026-01-31")
    }

    @Test func searchIgnoresCaseAndAccents() { #expect("Märklin GROẞ".folded == "marklin gross") }
}
