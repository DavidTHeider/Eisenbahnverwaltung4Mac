import Foundation

/// Numbers, prices and dates, as they are written in the chosen language.
@MainActor
enum Format {
    private static var locale: Locale { Language.shared.locale }

    static func euro(_ value: Double) -> String {
        value.formatted(.currency(code: "EUR").precision(.fractionLength(2)).locale(locale))
    }

    /// A missing price is no price of zero.
    static func price(_ value: Double?) -> String {
        value.map(euro) ?? t("ohne Angabe")
    }

    static func decimal(_ value: Double?) -> String {
        guard let value else { return "" }
        // „-0“ is a number for computers only.
        return (value == 0 ? 0 : value).formatted(.number.precision(.fractionLength(0...2)).locale(locale))
    }

    static func decimal(_ value: Int) -> String { decimal(Double(value)) }

    /// Without thousands separators: this one is typed over again.
    static func input(_ value: Double?, money: Bool = false) -> String {
        guard let value else { return "" }
        return value.formatted(.number.precision(.fractionLength((money ? 2 : 0)...2)).grouping(.never).locale(locale))
    }

    /// Where a file went, in words instead of a path.
    @MainActor static func place(_ path: String) -> String {
        let file = URL(fileURLWithPath: path)
        let folder = FileManager.default.displayName(atPath: file.deletingLastPathComponent().path)
        return t("„{datei}“ im Ordner „{ordner}“", ["datei": file.lastPathComponent, "ordner": folder])
    }

    static func plural(_ count: Int, _ one: String, _ many: String) -> String {
        "\(decimal(count)) \(count == 1 ? one : many)"
    }

    /// A stored date for reading. Whatever is not a date stays as it was
    /// written: „Frühjahr 1998“ is a perfectly good entry.
    static func date(_ value: String?) -> String {
        guard let value, !value.isEmpty else { return "" }
        guard let date = Dates.parseISO(value) else { return value }
        return date.formatted(
            .dateTime.day(.twoDigits).month(.twoDigits).year(.extended(minimumLength: 4)).locale(locale))
    }

    static func bytes(_ value: Int) -> String {
        Int64(value).formatted(.byteCount(style: .file).locale(locale))
    }

    static func missingNote(_ count: Int) -> String {
        count <= 0 ? "" : t("{anzahl} ohne Angabe", ["anzahl": plural(count, t("Datensatz"), t("Datensätze"))])
    }
}

enum Dates {
    /// Days are days: a purchase date has no time zone.
    private static let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = .current
        return calendar
    }()

    static func parseISO(_ text: String) -> Date? {
        let parts = text.prefix(10).split(separator: "-", omittingEmptySubsequences: false)
        guard parts.count == 3, parts[0].count == 4, let year = Int(parts[0]), let month = Int(parts[1]),
            let day = Int(parts[2])
        else { return nil }
        return date(year, month, day)
    }

    static func iso(_ date: Date) -> String {
        let parts = calendar.dateComponents([.year, .month, .day], from: date)
        return String(format: "%04d-%02d-%02d", parts.year ?? 0, parts.month ?? 0, parts.day ?? 0)
    }

    static var today: String { iso(Date()) }

    /// „12.3.2024“ or „12/03/2024“ becomes ISO; nil when it is no such date.
    static func isoFromInput(_ text: String) -> String? {
        guard let (day, month, year) = numbers(in: text), let found = date(year, month, day) else { return nil }
        return iso(found)
    }

    /// „31.02.2024“: written like a date, but there is no such day.
    static func isImpossible(_ text: String) -> Bool {
        guard let (day, month, year) = numbers(in: text) else { return false }
        return date(year, month, day) == nil
    }

    private static func numbers(in text: String) -> (day: Int, month: Int, year: Int)? {
        let parts = text.trimmed.split(whereSeparator: { "./-".contains($0) })
        guard parts.count == 3, parts[0].count <= 2, [2, 4].contains(parts[2].count), let day = Int(parts[0]),
            let month = Int(parts[1]), let year = Int(parts[2])
        else { return nil }
        // The core reads two digits the same way.
        return (day, month, parts[2].count == 4 ? year : year < 50 ? 2000 + year : 1900 + year)
    }

    private static func date(_ year: Int, _ month: Int, _ day: Int) -> Date? {
        let wanted = DateComponents(year: year, month: month, day: day)
        guard let date = calendar.date(from: wanted) else { return nil }
        // The 31st of February would quietly become the 3rd of March.
        let found = calendar.dateComponents([.year, .month, .day], from: date)
        return found.year == year && found.month == month && found.day == day ? date : nil
    }
}

enum Numbers {
    enum Parsed: Equatable {
        case empty
        case value(Double)
        case invalid
    }

    /// Reads „1.249,90“, „1,249.90“, „1.250“, „24,90 €“ and „249,-“ the way
    /// they are meant.
    static func parse(_ input: String) -> Parsed {
        var text = input.trimmed
        if text.isEmpty { return .empty }
        for sign in ["€", "EUR", "Euro"] {
            if text.hasPrefix(sign) { text = String(text.dropFirst(sign.count)).trimmed }
            if text.hasSuffix(sign) { text = String(text.dropLast(sign.count)).trimmed }
        }
        for nothing in [",--", ",-", ",–", ",—"] where text.hasSuffix(nothing) {
            text = String(text.dropLast(nothing.count))
        }
        text.removeAll(where: \.isWhitespace)

        let comma = text.lastIndex(of: ","), dot = text.lastIndex(of: ".")
        let normalised =
            if let comma, let dot, dot > comma {
                text.replacingOccurrences(of: ",", with: "")
            } else if comma != nil {
                text.replacingOccurrences(of: ".", with: "").replacingOccurrences(of: ",", with: ".")
            } else if text.wholeMatch(of: /[+-]?[1-9]\d{0,2}(\.\d{3})+/) != nil {
                // Nobody types three decimals: these are thousands.
                text.replacingOccurrences(of: ".", with: "")
            } else {
                text
            }
        // `Double` also reads „nan“, „inf“ and hexadecimal. None is a price.
        guard normalised.allSatisfy({ $0.isASCII && ($0.isNumber || "+-.".contains($0)) }),
            let value = Double(normalised), value.isFinite
        else { return .invalid }
        return .value(value)
    }
}

extension String {
    var trimmed: String { trimmingCharacters(in: .whitespacesAndNewlines) }
    /// Nil for a blank text — most fields of the core are „nothing or something“.
    var nonBlank: String? { trimmed.isEmpty ? nil : trimmed }

    /// For comparing words the way a person does: case and accents do not count.
    var folded: String {
        trimmed.replacingOccurrences(of: "ß", with: "ss")
            .folding(options: [.caseInsensitive, .diacriticInsensitive], locale: nil)
    }
}
