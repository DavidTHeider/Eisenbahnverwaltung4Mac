import PDFKit
import SwiftUI

/// Something for paper: finished pages, each one drawn on its own.
struct PrintDocument {
    /// Names the print job and the suggested PDF file.
    let title: String
    var landscape = false
    let pages: [AnyView]

    /// A4 in points.
    static let portrait = CGSize(width: 595, height: 842)
    var size: CGSize {
        landscape ? CGSize(width: Self.portrait.height, height: Self.portrait.width) : Self.portrait
    }
}

/// Turns pages into a PDF. Text stays text and lines stay lines, so nothing
/// gets blurred on paper.
@MainActor
private final class PDFWriter {
    private let data = NSMutableData()
    private let context: CGContext
    private let size: CGSize

    init?(size: CGSize) {
        var box = CGRect(origin: .zero, size: size)
        guard let consumer = CGDataConsumer(data: data),
            let context = CGContext(consumer: consumer, mediaBox: &box, nil)
        else { return nil }
        self.context = context
        self.size = size
    }

    func add(_ page: AnyView) {
        // Always light: dark mode has no business on paper.
        let renderer = ImageRenderer(
            content: page.frame(width: size.width, height: size.height)
                .background(.white)
                .environment(\.colorScheme, .light)
                .environment(\.locale, Language.shared.locale))
        // Finer than a point, or hairlines are rounded away.
        renderer.scale = 4
        context.beginPDFPage(nil)
        renderer.render { _, draw in draw(self.context) }
        context.endPDFPage()
    }

    func finish() -> Data {
        context.closePDF()
        return data as Data
    }
}

/// Draws the pages of a large collection one after the other and lets the
/// window breathe in between. Thousands of records take seconds.
@MainActor @Observable
final class PrintPreparation {
    static let shared = PrintPreparation()

    private(set) var isRunning = false
    private(set) var page = 0
    private(set) var count = 0
    private var isCancelled = false

    /// One after the other: a second one waits. Nil when it was stopped.
    func pdf(_ document: PrintDocument) async -> Data? {
        while isRunning { try? await Task.sleep(for: .milliseconds(50)) }
        guard let writer = PDFWriter(size: document.size) else { return nil }
        isRunning = true
        isCancelled = false
        page = 0
        count = document.pages.count
        defer { isRunning = false }
        for view in document.pages {
            autoreleasepool { writer.add(view) }
            page += 1
            // A pause, not a yield: events of the window are not tasks.
            try? await Task.sleep(for: .milliseconds(1))
            if isCancelled { return nil }
        }
        return writer.finish()
    }

    func cancel() { isCancelled = true }
}

@MainActor
enum Printing {
    /// The pages as a PDF, in one go.
    static func pdf(_ document: PrintDocument) -> Data {
        guard let writer = PDFWriter(size: document.size) else { return Data() }
        document.pages.forEach(writer.add)
        return writer.finish()
    }

    /// The usual print dialog, including „Als PDF sichern“.
    /// `window`: the one it hangs on; a sheet passes itself.
    static func run(_ document: PrintDocument, over window: NSWindow? = nil) {
        Task {
            guard let data = await PrintPreparation.shared.pdf(document), let pdf = PDFDocument(data: data) else { return }
            show(pdf, of: document, over: window)
        }
    }

    private static func show(_ pdf: PDFDocument, of document: PrintDocument, over window: NSWindow?) {
        let info = NSPrintInfo.shared.copy() as? NSPrintInfo ?? NSPrintInfo()
        info.orientation = document.landscape ? .landscape : .portrait
        info.jobDisposition = .spool
        info.topMargin = 0
        info.bottomMargin = 0
        info.leftMargin = 0
        info.rightMargin = 0
        guard let operation = pdf.printOperation(for: info, scalingMode: .pageScaleToFit, autoRotate: false)
        else { return }
        operation.jobTitle = document.title
        operation.showsPrintPanel = true
        // The sheet, if one is open: its window could not show the dialog before
        // the sheet is gone.
        if let window = window ?? NSApp.keyWindow ?? NSApp.mainWindow {
            operation.runModal(for: window, delegate: nil, didRun: nil, contextInfo: nil)
        } else {
            operation.run()
        }
    }
}

/// The frame every printed page shares: margins, heading, foot with the date.
struct PrintPage<Content: View>: View {
    let title: String
    var subtitle: String?
    let number: Int
    let count: Int
    @ViewBuilder let content: Content

    static var margin: CGFloat { 42 }

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title).font(.system(size: 16, weight: .semibold))
                if let subtitle { Text(subtitle).font(.system(size: 9)).foregroundStyle(.secondary) }
            }
            content
            Spacer(minLength: 0)
            HStack {
                Text(Format.date(Dates.today))
                Spacer()
                Text(t("Seite {seite} von {anzahl}", ["seite": number, "anzahl": count]))
            }
            .font(.system(size: 8))
            .foregroundStyle(.secondary)
        }
        .padding(Self.margin)
        .foregroundStyle(.black)
    }
}

extension View {
    /// Says what „Drucken“ means while this view is on screen.
    func printable(_ build: @escaping @MainActor () async -> PrintDocument?) -> some View {
        modifier(Printable(build: build))
    }
}

private struct Printable: ViewModifier {
    @Environment(AppModel.self) private var app
    @State private var id = UUID()
    let build: @MainActor () async -> PrintDocument?

    func body(content: Content) -> some View {
        content
            .onAppear {
                app.printable = build
                app.printableOwner = id
            }
            // The new view may appear before the old one is gone.
            .onDisappear {
                guard app.printableOwner == id else { return }
                app.printable = nil
                app.printableOwner = nil
            }
    }
}

extension Array {
    /// Cuts rows into pages. Never empty: an empty table is a page as well.
    func pages(of size: Int) -> [[Element]] {
        guard !isEmpty else { return [[]] }
        return stride(from: 0, to: count, by: size).map { Array(self[$0..<Swift.min($0 + size, count)]) }
    }
}
