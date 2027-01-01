// Damn's SwiftUI host (decision 33). The app's components run in its
// native core (Rust); this draws what they show with SwiftUI's own views
// and sends what the user does back. The same file serves every app.

import SwiftUI
import CoreText
import AuthenticationServices
import AVKit
#if os(iOS)
import UIKit
#else
import AppKit
import UniformTypeIdentifiers
#endif

@_silgen_name("ely_ui_start")
func ely_ui_start() -> UnsafeMutablePointer<CChar>?
@_silgen_name("ely_ui_event")
func ely_ui_event(_ id: UInt32, _ event: UnsafePointer<CChar>, _ value: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>?
@_silgen_name("ely_ui_free")
func ely_ui_free(_ text: UnsafeMutablePointer<CChar>?)

/// A value the core sent: JSON.
enum Value: Decodable, Equatable {
    case null, bool(Bool), number(Double), text(String), list([Value]), record([String: Value])

    init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null }
        else if let b = try? c.decode(Bool.self) { self = .bool(b) }
        else if let n = try? c.decode(Double.self) { self = .number(n) }
        else if let t = try? c.decode(String.self) { self = .text(t) }
        else if let l = try? c.decode([Value].self) { self = .list(l) }
        else { self = .record(try c.decode([String: Value].self)) }
    }

    var text: String? {
        switch self {
        case .text(let t): return t
        case .number(let n): return n == n.rounded() && abs(n) < 1e15 ? String(Int(n)) : String(n)
        case .bool(let b): return b ? "true" : "false"
        default: return nil
        }
    }
    var number: Double? { if case .number(let n) = self { return n } else { return nil } }
    var bool: Bool? { if case .bool(let b) = self { return b } else { return nil } }
}

/// One view the core shows.
struct Node: Decodable, Identifiable {
    let id: Int
    let key: String
    let type: String
    let args: [String: Value]
    let values: [String]
    let events: [String]
    let children: [Node]

    func text(_ name: String) -> String? { args[name]?.text }
    func number(_ name: String) -> CGFloat? { args[name]?.number.map { CGFloat($0) } }
    func bool(_ name: String) -> Bool? { args[name]?.bool }
    var shown: String { values.joined() }
}

private struct Answer: Decodable {
    let theme: ThemeSet?
    let tree: Node?
    let error: String?
    let out: String?
    let history: History?
    let section: String?
    let jump: Bool?
    let effects: [Effect]?
    /// What the core asks of the host (a sign-in sheet), answered with `$answer`.
    let asks: [Ask]?
    /// When to call the core back (ms): a timer, or a handler that waits.
    let wake: Double?
}

/// `{"id": 1, "kind": "signin", "url": "https://...", "scheme": "com.example.app"}`
private struct Ask: Decodable {
    let id: Int
    let kind: String
    let url: String?
    let scheme: String?
    /// files.pick: what it takes, several or one, and the camera.
    let accept: [String]?
    let exts: [String]?
    let multiple: Bool?
    let camera: String?
    /// apphost.tell: what it's told.
    let tell: [String: Told]?
}

/// A plain value in an apphost.tell.
private enum Told: Decodable {
    case text(String), number(Double), flag(Bool), none
    init(from d: Decoder) throws {
        let c = try d.singleValueContainer()
        if let b = try? c.decode(Bool.self) { self = .flag(b) }
        else if let n = try? c.decode(Double.self) { self = .number(n) }
        else if let s = try? c.decode(String.self) { self = .text(s) }
        else { self = .none }
    }
    var any: Any {
        switch self {
        case .text(let s): s
        case .number(let n): NSNumber(value: n)
        case .flag(let b): b
        case .none: NSNull()
        }
    }
}

/// The sign-in sheet's window: the app's key window.
private final class SheetAnchor: NSObject, ASWebAuthenticationPresentationContextProviding {
    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        #if os(iOS)
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.flatMap { $0.windows }.first { $0.isKeyWindow } ?? ASPresentationAnchor()
        #else
        return NSApplication.shared.keyWindow ?? ASPresentationAnchor()
        #endif
    }
}

/// Something the core asks the host to do (share.file, clipboard): a file
/// to share (its name and bytes in base64), text or a PNG to copy.
private struct Effect: Decodable {
    let share: String?
    let bytes: String?
    let copy: String?
    let copyPicture: String?
    let shareText: String?
    let link: Bool?
    let title: String?
}

/// Do what the core asked: on a phone the share sheet and the pasteboard;
/// on a Mac the Downloads folder and the pasteboard.
private func perform(_ e: Effect) {
    if let text = e.shareText {
        #if os(iOS)
        // A link is shared as an address (apps show its page), else as text.
        let item: Any = (e.link ?? false) ? (URL(string: text) as Any? ?? text) : text
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        if var top = scene?.windows.first(where: { $0.isKeyWindow })?.rootViewController ?? scene?.windows.first?.rootViewController {
            while let shown = top.presentedViewController { top = shown }
            let sheet = UIActivityViewController(activityItems: [item], applicationActivities: nil)
            if let title = e.title { sheet.setValue(title, forKey: "subject") }
            sheet.popoverPresentationController?.sourceView = top.view
            sheet.popoverPresentationController?.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.midY, width: 0, height: 0)
            sheet.popoverPresentationController?.permittedArrowDirections = []
            top.present(sheet, animated: true)
        }
        #else
        // A Mac: the pasteboard.
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        #endif
    }
    if let text = e.copy {
        #if os(iOS)
        UIPasteboard.general.string = text
        #else
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        #endif
    }
    if let b64 = e.copyPicture, let png = Data(base64Encoded: b64) {
        #if os(iOS)
        UIPasteboard.general.setData(png, forPasteboardType: "public.png")
        #else
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setData(png, forType: .png)
        #endif
    }
    if let name = e.share, let data = Data(base64Encoded: e.bytes ?? "") {
        #if os(iOS)
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(name)
        guard (try? data.write(to: url)) != nil else { return }
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        guard var top = scene?.windows.first(where: { $0.isKeyWindow })?.rootViewController ?? scene?.windows.first?.rootViewController else { return }
        while let shown = top.presentedViewController { top = shown }
        let sheet = UIActivityViewController(activityItems: [url], applicationActivities: nil)
        // On an iPad the sheet points at the middle of the screen.
        sheet.popoverPresentationController?.sourceView = top.view
        sheet.popoverPresentationController?.sourceRect = CGRect(x: top.view.bounds.midX, y: top.view.bounds.midY, width: 0, height: 0)
        sheet.popoverPresentationController?.permittedArrowDirections = []
        top.present(sheet, animated: true)
        #else
        let dir = FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask).first ?? FileManager.default.temporaryDirectory
        let stem = (name as NSString).deletingPathExtension, ext = (name as NSString).pathExtension
        var url = dir.appendingPathComponent(name)
        var n = 2
        while FileManager.default.fileExists(atPath: url.path) {
            url = dir.appendingPathComponent(ext.isEmpty ? "\(stem) (\(n))" : "\(stem) (\(n)).\(ext)")
            n += 1
        }
        try? data.write(to: url)
        #endif
    }
}

/// One of a theme's values: a colour or a font's name, or a number (its corners).
struct ThemeValue: Decodable {
    let text: String?
    let number: Double?

    init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        text = try? c.decode(String.self)
        number = try? c.decode(Double.self)
    }
}

/// `theme { primary: "#1F3A5F" }` and `theme dark { ... }`: the app's
/// colours by role, its font and its corners.
struct ThemeSet: Decodable {
    let light: [String: ThemeValue]?
    let dark: [String: ThemeValue]?

    func has(_ role: String) -> Bool { light?[role] != nil || dark?[role] != nil }
    var font: String? { dark?["font"]?.text ?? light?["font"]?.text }
    var headingFont: String? { dark?["headingFont"]?.text ?? light?["headingFont"]?.text }
    var radius: Double? { light?["radius"]?.number ?? dark?["radius"]?.number }
}

nonisolated(unsafe) var appTheme = ThemeSet(light: nil, dark: nil)

/// A role's colour, in the light or dark theme as the system is.
func role(_ name: String) -> Color? {
    let light = appTheme.light?[name]?.text.flatMap(plainColor)
    let dark = appTheme.dark?[name]?.text.flatMap(plainColor) ?? light
    guard let light, let dark else { return dark }
    #if os(iOS)
    let l = UIColor(light), d = UIColor(dark)
    return Color(uiColor: UIColor { $0.userInterfaceStyle == .dark ? d : l })
    #else
    let l = NSColor(light), d = NSColor(dark)
    return Color(nsColor: NSColor(name: nil) { $0.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? d : l })
    #endif
}

/// Time travel (a development build): which recorded change is showing.
struct History: Decodable {
    let at: Int
    let of: Int
    let label: String
}

/// The screen: the tree the core showed last.
@MainActor
final class Screen: ObservableObject {
    @Published var tree: Node?
    @Published var error: String?
    @Published var history: History?
    /// nav.go("/pricing#plans"): the section to scroll to, once (counted, so
    /// the same section asked for again scrolls again).
    @Published var seek: Seek?
    private var seeks = 0

    init() {
        take(ely_ui_start())
    }

    /// `value` is JSON: `null`, `true`, `"text"`, `0.5`.
    func send(_ node: Node, _ event: String, _ value: String = "null") {
        guard node.events.contains(event) else { return }
        take(ely_ui_event(UInt32(node.id), event, value))
    }

    func send(_ node: Node, _ event: String, text: String) {
        let json = (try? JSONEncoder().encode(text)).flatMap { String(data: $0, encoding: .utf8) } ?? "null"
        send(node, event, json)
    }

    /// `$back`, `$forward`: step through the recorded changes.
    func travel(_ step: String) {
        take(ely_ui_event(0, step, "null"))
    }

    /// The window's shape, for screen.width(), safeArea(), keyboardHeight()
    /// and fold(): its size and insets in points, the keyboard, the hinge.
    private var area = CGSize.zero
    private var insets = EdgeInsets()
    private var keyboard: CGFloat = 0
    private var hinge: (state: String, angle: Double)? = nil
    private var hinges: [CGRect] = []
    private var sent = ""
    private var still = false

    /// The system's Reduce Motion changed (screen.reducedMotion()).
    func calm(_ on: Bool) {
        still = on
        report()
    }

    /// The safe content's size and the insets around it (the bottom one has
    /// the keyboard in it while it shows).
    func resize(_ s: CGSize, _ e: EdgeInsets) {
        area = s
        insets = e
        report()
    }

    func keyboardFrame(_ top: CGFloat, screenHeight: CGFloat) {
        keyboard = max(0, screenHeight - top)
        report()
    }

    /// The app went to the background, or came back (screen.hidden()).
    func background(_ away: Bool) {
        take(ely_ui_event(0, "$hidden", away ? "true" : "false"))
    }

    func hinged(_ state: String?, _ angle: Double, _ folds: [CGRect]) {
        hinge = state.map { ($0, angle) }
        hinges = folds
        report()
    }

    private func report() {
        guard area.width > 0 else { return }
        let w = area.width + insets.leading + insets.trailing
        let h = area.height + insets.top + insets.bottom
        let bottom = max(0, insets.bottom - keyboard)
        var fold = "{\"state\":\"none\"}"
        if let hinge {
            let rects = hinges.map { "{\"x\":\(Double($0.minX)),\"y\":\(Double($0.minY)),\"w\":\(Double($0.width)),\"h\":\(Double($0.height))}" }
            let panels = hinge.state == "closed" ? 1 : hinges.count + 1
            fold = "{\"state\":\"\(hinge.state)\",\"angle\":\(hinge.angle),\"panels\":\(panels),\"hinges\":[\(rects.joined(separator: ","))]}"
        }
        let app = (try? JSONEncoder().encode(Bundle.main.bundleIdentifier ?? "")).flatMap { String(data: $0, encoding: .utf8) } ?? "\"\""
        let json = "{\"app\":\(app),\"w\":\(Double(w)),\"h\":\(Double(h)),\"keyboard\":\(Double(keyboard)),\"still\":\(still),\"safe\":{\"top\":\(Double(insets.top)),\"bottom\":\(Double(bottom)),\"left\":\(Double(insets.leading)),\"right\":\(Double(insets.trailing))},\"fold\":\(fold)}"
        guard json != sent else { return }
        sent = json
        take(ely_ui_event(0, "$size", json))
    }

    private func take(_ reply: UnsafeMutablePointer<CChar>?) {
        guard let reply else { return }
        let json = String(cString: reply)
        ely_ui_free(reply)
        guard let answer = try? JSONDecoder().decode(Answer.self, from: Data(json.utf8)) else {
            error = "the core sent something that isn't a screen"
            return
        }
        if let out = answer.out, !out.isEmpty { print(out, terminator: "") }
        if let t = answer.theme { appTheme = t }
        if let tree = answer.tree { self.tree = tree; error = nil }
        history = answer.history
        if let e = answer.error { error = e }
        if let s = answer.section {
            seeks += 1
            seek = Seek(name: s, n: seeks, jump: answer.jump ?? false)
        }
        for e in answer.effects ?? [] {
            perform(e)
        }
        for a in answer.asks ?? [] {
            ask(a)
        }
        waking?.cancel()
        waking = nil
        if let ms = answer.wake {
            let work = DispatchWorkItem { [weak self] in
                self?.take(ely_ui_event(0, "$wake", "null"))
            }
            waking = work
            DispatchQueue.main.asyncAfter(deadline: .now() + ms / 1000, execute: work)
        }
    }

    private var waking: DispatchWorkItem?
    private var sessions: [Int: ASWebAuthenticationSession] = [:]
    private let anchor = SheetAnchor()

    /// The core's answer to an ask: `{"id": 1, "value": ...}`.
    private func answer(_ id: Int, _ value: [String: String]) {
        let json = (try? JSONEncoder().encode(value)).flatMap { String(data: $0, encoding: .utf8) } ?? "null"
        take(ely_ui_event(0, "$answer", "{\"id\":\(id),\"value\":\(json)}"))
    }

    /// The files the user chose, for files.pick: `{"files": [{name, type, bytes}]}`, bytes in base64.
    private func answerFiles(_ id: Int, _ files: [(name: String, type: String, bytes: Data)]) {
        let list = files.map { ["name": $0.name, "type": $0.type, "bytes": $0.bytes.base64EncodedString()] }
        let json = (try? JSONSerialization.data(withJSONObject: ["files": list])).flatMap { String(data: $0, encoding: .utf8) } ?? "{\"files\":[]}"
        take(ely_ui_event(0, "$answer", "{\"id\":\(id),\"value\":\(json)}"))
    }

    /// What an apphost.tell's listener is told (`$told`).
    private func told(_ id: Int, _ value: [String: Any], _ last: Bool) {
        guard let d = try? JSONSerialization.data(withJSONObject: ["id": id, "value": value, "last": last]), let json = String(data: d, encoding: .utf8) else { return }
        take(ely_ui_event(0, "$told", json))
    }

    private func ask(_ a: Ask) {
        #if os(macOS)
        if a.kind == "tracking" {
            ElysiumTrackers.shared.ask(a.id, a.tell?.mapValues(\.any) ?? [:]) { [weak self] id, value, last in
                nonisolated(unsafe) let value = value
                DispatchQueue.main.async { self?.told(id, value, last) }
            }
            return
        }
        if a.kind == "microphone" || a.kind == "camera" {
            ElysiumRecorders.shared.ask(a.id, a.tell?.mapValues(\.any) ?? [:]) { [weak self] id, value, last in
                nonisolated(unsafe) let value = value
                DispatchQueue.main.async { self?.told(id, value, last) }
            }
            return
        }
        #endif
        if a.kind == "pick" {
            #if os(iOS)
            ElysiumPicker.pick(accept: a.accept ?? [], multiple: a.multiple ?? false, camera: a.camera ?? "") { [weak self] files in
                self?.answerFiles(a.id, files)
            }
            #else
            // A Mac: the system's open panel.
            let panel = NSOpenPanel()
            panel.allowsMultipleSelection = a.multiple ?? false
            panel.canChooseDirectories = false
            // What it takes: the kinds ("video/*": every film the Mac knows), and the endings.
            let kinds: [UTType] = (a.accept ?? []).compactMap {
                switch $0.trimmingCharacters(in: .whitespaces).lowercased() {
                case "image/*": .image
                case "video/*": .movie
                case "audio/*": .audio
                case "text/*": .text
                default: nil
                }
            } + (a.exts ?? []).compactMap { UTType(filenameExtension: $0) }
            if !kinds.isEmpty { panel.allowedContentTypes = kinds }
            panel.begin { [weak self] response in
                let urls = response == .OK ? panel.urls : []
                // Their paths: the core reads them, if they're wanted read at all.
                guard let d = try? JSONSerialization.data(withJSONObject: ["id": a.id, "value": ["paths": urls.map(\.path)]]), let json = String(data: d, encoding: .utf8) else { return }
                self?.take(ely_ui_event(0, "$answer", json))
            }
            #endif
            return
        }
        guard a.kind == "signin", let text = a.url, let url = URL(string: text), let scheme = a.scheme else {
            answer(a.id, ["error": "the host can't do \(a.kind)"])
            return
        }
        // The system's sign-in sheet: it shares the browser's sign-ins and
        // closes when the provider sends it to the app's scheme.
        let session = ASWebAuthenticationSession(url: url, callbackURLScheme: scheme) { [weak self] came, failed in
            DispatchQueue.main.async {
                guard let self else { return }
                self.sessions[a.id] = nil
                if let came {
                    self.answer(a.id, ["url": came.absoluteString])
                } else if let e = failed as? ASWebAuthenticationSessionError, e.code == .canceledLogin {
                    self.answer(a.id, ["error": "closed"])
                } else {
                    self.answer(a.id, ["error": failed?.localizedDescription ?? "the sign-in sheet failed"])
                }
            }
        }
        session.presentationContextProvider = anchor
        sessions[a.id] = session
        if !session.start() {
            sessions[a.id] = nil
            answer(a.id, ["error": "the sign-in sheet didn't open"])
        }
    }
}

struct Seek: Equatable {
    let name: String
    let n: Int
    /// nav.jumpTo: there at once, not smoothly.
    var jump = false
}

/// A scroll area that scrolls to a view with anchor="..." when nav asks for it.
struct Seeking<Content: View>: View {
    @ObservedObject var screen: Screen
    let content: Content
    init(_ screen: Screen, @ViewBuilder _ content: () -> Content) {
        self.screen = screen
        self.content = content()
    }
    var body: some View {
        ScrollViewReader { proxy in
            content.onChange(of: screen.seek) { _, s in
                guard let s else { return }
                if s.jump {
                    proxy.scrollTo("anchor:" + s.name, anchor: .top)
                } else {
                    withAnimation { proxy.scrollTo("anchor:" + s.name, anchor: .top) }
                }
            }
        }
    }
}

/// onScroll: how far a ScrollView is scrolled, in points, while it moves.
struct ToldScroll: ViewModifier {
    let node: Node
    let screen: Screen
    let across: Bool
    @ViewBuilder func body(content: Content) -> some View {
        if node.events.contains("onScroll") {
            content.background(GeometryReader { g in
                Color.clear.onChange(of: scrolled(g)) { _, at in tell(at) }
            })
        } else {
            content
        }
    }
    // (Functions with their types said: in one expression with the view,
    // a slower Mac's Swift gives up working the types out.)
    private func scrolled(_ g: GeometryProxy) -> CGFloat {
        let f: CGRect = g.frame(in: .named("scroll-\(node.id)"))
        return across ? -f.minX : -f.minY
    }
    private func tell(_ at: CGFloat) {
        let half: CGFloat = (max(0, at) * 2).rounded() / 2
        screen.send(node, "onScroll", String(Double(half)))
    }
}

/// anchor="pricing": the place nav.go("/#pricing") scrolls to.
private struct AnchorId: ViewModifier {
    let name: String?
    @ViewBuilder func body(content: Content) -> some View {
        if let name { content.id("anchor:" + name) } else { content }
    }
}

private let named: [String: Color] = [
    "red": .red, "green": .green, "blue": .blue, "black": .black, "white": .white, "grey": .gray, "gray": .gray,
    "orange": .orange, "yellow": .yellow, "purple": .purple, "pink": .pink, "teal": .teal, "transparent": .clear,
]

func color(_ v: String?) -> Color? {
    guard let v else { return nil }
    // "surface/50": a colour or role at 50% opacity.
    if let slash = v.lastIndex(of: "/"), slash > v.startIndex,
       let pct = Double(v[v.index(after: slash)...].trimmingCharacters(in: .whitespaces).replacingOccurrences(of: "%", with: "")) {
        let base = v[..<slash].trimmingCharacters(in: .whitespaces)
        return color(base)?.opacity(min(max(pct / 100, 0), 1))
    }
    if appTheme.has(v) { return role(v) }
    return plainColor(v)
}

/// A colour's name or its hex code (`#1F3A5F`), as a Color.
func plainColor(_ v: String) -> Color? {
    if let c = named[v.lowercased()] { return c }
    var hex = v.hasPrefix("#") ? String(v.dropFirst()) : v
    if hex.count == 3 { hex = hex.map { "\($0)\($0)" }.joined() }
    // #rrggbbaa: its opacity last, as in CSS.
    if hex.count == 8, let n = UInt32(hex, radix: 16) {
        let r = Double((n >> 24) & 255) / 255
        let g = Double((n >> 16) & 255) / 255
        let b = Double((n >> 8) & 255) / 255
        return Color(red: r, green: g, blue: b).opacity(Double(n & 255) / 255)
    }
    guard hex.count == 6, let n = UInt32(hex, radix: 16) else { return nil }
    return Color(red: Double((n >> 16) & 255) / 255, green: Double((n >> 8) & 255) / 255, blue: Double(n & 255) / 255)
}

/// A font's name for `.custom`: a family as it is, or a file the app carries
/// ("assets/fonts/Geist.ttf"), registered once and named by its PostScript name.
nonisolated(unsafe) var fontFiles: [String: String] = [:]
func fontName(_ name: String) -> String {
    let lower = name.lowercased()
    guard lower.hasSuffix(".ttf") || lower.hasSuffix(".otf") else { return name }
    if let known = fontFiles[name] { return known }
    var found = name
    if let url = Bundle.main.resourceURL?.appendingPathComponent(name),
       let data = CGDataProvider(url: url as CFURL), let font = CGFont(data) {
        CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil)
        found = (font.postScriptName as String?) ?? name
    }
    fontFiles[name] = found
    return found
}

extension View {
    /// A Screen's bar with its title, or none (showTitle={false}).
    @ViewBuilder func titleBar(_ shown: Bool) -> some View {
        #if os(iOS)
        toolbar(shown ? .automatic : .hidden, for: .navigationBar)
        #else
        toolbar(shown ? .automatic : .hidden, for: .windowToolbar)
        #endif
    }
}

/// padding={12}, or by side as in CSS: "12 20" (top and bottom, then the
/// sides), "12 20 8" (top, sides, bottom), "12 20 8 4" (top, right, bottom, left).
/// radius={8}, or each corner as CSS writes them ("14 0 0 14": top-left,
/// top-right, bottom-right, bottom-left), or nil when it has none.
func corners(_ v: String?) -> [CGFloat]? {
    let n = (v ?? "").split(separator: " ").compactMap { Double($0.replacingOccurrences(of: "px", with: "")) }.map { CGFloat($0) }
    switch n.count {
    case 0: return nil
    case 1: return [n[0], n[0], n[0], n[0]]
    case 2: return [n[0], n[1], n[0], n[1]]
    case 3: return [n[0], n[1], n[2], n[1]]
    default: return [n[0], n[1], n[2], n[3]]
    }
}

/// A rectangle with those corners (each grown by grow, as a spread shadow's).
func roundedShape(_ r: [CGFloat], grow: CGFloat = 0) -> UnevenRoundedRectangle {
    UnevenRoundedRectangle(topLeadingRadius: max(0, r[0] + grow), bottomLeadingRadius: max(0, r[3] + grow), bottomTrailingRadius: max(0, r[2] + grow), topTrailingRadius: max(0, r[1] + grow))
}

func sides(_ v: String?) -> EdgeInsets {
    let n = (v ?? "").split(separator: " ").compactMap { Double($0.replacingOccurrences(of: "px", with: "")) }.map { CGFloat($0) }
    switch n.count {
    case 1: return EdgeInsets(top: n[0], leading: n[0], bottom: n[0], trailing: n[0])
    case 2: return EdgeInsets(top: n[0], leading: n[1], bottom: n[0], trailing: n[1])
    case 3: return EdgeInsets(top: n[0], leading: n[1], bottom: n[2], trailing: n[1])
    case 4: return EdgeInsets(top: n[0], leading: n[3], bottom: n[2], trailing: n[1])
    default: return EdgeInsets()
    }
}

/// A variable font at a weight, by its `wght` axis; nil for a font of one weight.
func varied(_ name: String, size: CGFloat, weight: CGFloat) -> Font? {
    let wght = 0x77676874
    let base = CTFontCreateWithName(name as CFString, size, nil)
    guard let axes = CTFontCopyVariationAxes(base) as? [[String: Any]] else { return nil }
    let key = kCTFontVariationAxisIdentifierKey as String
    guard axes.contains(where: { ($0[key] as? Int) == wght }) else { return nil }
    let desc = CTFontDescriptorCreateCopyWithVariation(CTFontCopyFontDescriptor(base), wght as CFNumber, min(1000, max(1, weight)))
    return Font(CTFontCreateWithFontDescriptor(desc, size, nil))
}

/// A picture in its box: all of it seen, the box covered, or stretched over it.
@ViewBuilder func fitted(_ image: Image, _ fit: String?) -> some View {
    if fit == "cover" {
        Color.clear.overlay(image.resizable().scaledToFill()).clipped()
    } else if fit == "fill" {
        image.resizable()
    } else {
        image.resizable().scaledToFit()
    }
}

/// A picture from the app's `assets` folder, which the build puts in the app.
/// (A path from the root, such as a picked file's, is read as it is.)
func bundled(_ path: String) -> Image? {
    guard let file = path.hasPrefix("/") ? path : Bundle.main.resourceURL?.appendingPathComponent(path).path else { return nil }
    #if os(iOS)
    return UIImage(contentsOfFile: file).map { Image(uiImage: $0) }
    #else
    return NSImage(contentsOfFile: file).map { Image(nsImage: $0) }
    #endif
}

/// Draws one view and what it holds.
/// Whether a view is already inside something that scrolls.
private struct ScrollingKey: EnvironmentKey { static let defaultValue = false }
extension EnvironmentValues {
    var scrolling: Bool {
        get { self[ScrollingKey.self] }
        set { self[ScrollingKey.self] = newValue }
    }
}

/// What a view's parent asks of it: to fill the room across a Column (or
/// a Row) with align="stretch" or a Grid's cell, and along a Row (or a
/// Column) with `grow`. SwiftUI views keep their own size unless told.
struct Parent: Equatable {
    var row = false
    var stretch = false
    var cell = false
    /// fill: its views share its height (a component given grow).
    var fill = false
}
private struct ParentKey: EnvironmentKey { static let defaultValue = Parent() }
extension EnvironmentValues {
    var parent: Parent {
        get { self[ParentKey.self] }
        set { self[ParentKey.self] = newValue }
    }
}

struct NodeView: View {
    let node: Node
    @ObservedObject var screen: Screen
    @Environment(\.scrolling) private var scrolling
    @Environment(\.parent) private var parent

    var body: some View {
        styled(content)
    }

    /// A Link's text (in Text's type, underlined unless underline={false}),
    /// or the views it holds (a picture, a pill).
    @ViewBuilder private var linkLabel: some View {
        if node.children.isEmpty {
            Text(node.shown)
                .font(textFont)
                .kerning(CGFloat(node.number("letterSpacing") ?? 0))
                .underline(node.bool("underline") != false)
                .foregroundStyle(color(node.text("color")) ?? role("primary") ?? .accentColor)
        } else {
            VStack(alignment: .leading, spacing: 0) { kids }
        }
    }

    /// A Button's label, or the views it holds (an icon and a label).
    @ViewBuilder private var buttonLabel: some View {
        if node.children.isEmpty {
            Text(node.text("label") ?? node.values.first ?? "").font(typeFont)
                .kerning(CGFloat(node.number("letterSpacing") ?? 0))
                .lineLimit(node.number("lines").map { max(1, Int($0)) })
        } else {
            HStack(spacing: 8) { kids }
        }
    }

    /// size, weight and font on a Button or a TextField (nil: the system's).
    private var typeFont: Font? {
        // tabular={true}: every digit as wide.
        guard let f = typeFace else { return node.bool("tabular") == true ? Font.body.monospacedDigit() : nil }
        return node.bool("tabular") == true ? f.monospacedDigit() : f
    }

    private var typeFace: Font? {
        let size = node.number("size")
        let w = node.number("weight")
        // The theme's font, unless it names its own.
        let asked = node.text("font")
        let family = (asked == "heading" ? (appTheme.headingFont ?? appTheme.font) : asked == "body" || asked == nil ? appTheme.font : asked).map(fontName)
        guard size != nil || w != nil || family != nil else { return nil }
        #if os(macOS)
        let usual: Double = 13
        #else
        let usual: Double = 17
        #endif
        let s = size ?? (w != nil || asked != nil ? 17 : usual)
        let all: [Font.Weight] = [.ultraLight, .thin, .light, .regular, .medium, .semibold, .bold, .heavy, .black]
        let weight = w.map { all[max(0, min(8, Int(($0 / 100).rounded()) - 1))] } ?? .regular
        if let f = family {
            if let w, let v = varied(f, size: s, weight: w) { return v }
            return .custom(f, size: s).weight(weight)
        }
        return .system(size: s, weight: weight)
    }

    private var kids: some View {
        ForEach(node.children, id: \.key) { NodeView(node: $0, screen: screen) }
            // A Sheet stretches its views across it, as on the web and Flutter.
            .environment(\.parent, Parent(row: node.type == "Row", stretch: node.text("align") == "stretch" || node.type == "Sheet", cell: node.type == "Grid", fill: node.bool("fill") == true))
    }

    /// Fill the room: across from a stretching parent or a Grid, along with `grow`.
    private var fillsWidth: Bool { parent.cell || (parent.stretch && !parent.row) || (node.number("grow") != nil && parent.row) }
    private var fillsHeight: Bool { (parent.stretch && parent.row) || ((node.number("grow") != nil || parent.fill) && !parent.row) }

    /// A Text's font: its family (or the theme's heading or body font), size,
    /// weight and figures.
    /// A Text's text, or the Spans it holds: runs of one paragraph, each in
    /// its own style (bolder, coloured, on a tint).
    private var spans: AttributedString {
        let runs = node.children.filter { $0.type == "Span" }
        // strike: a line through it, on a run or on the whole Text.
        let struck = node.bool("strike") == true
        if runs.isEmpty {
            var all = AttributedString(node.shown)
            if struck { all.strikethroughStyle = .single }
            return all
        }
        var out = AttributedString()
        let all: [Font.Weight] = [.ultraLight, .thin, .light, .regular, .medium, .semibold, .bold, .heavy, .black]
        for r in runs {
            // wrap: false keeps it on one line (spaces and hyphens that don't break).
            var piece = AttributedString(r.bool("wrap") == false ? r.shown.replacingOccurrences(of: " ", with: "\u{00A0}").replacingOccurrences(of: "-", with: "\u{2011}") : r.shown)
            let w: Font.Weight? = r.number("weight").map { all[max(0, min(8, Int(($0 / 100).rounded()) - 1))] } ?? (r.bool("bold") == true ? Font.Weight.bold : nil)
            if w != nil || r.number("size") != nil || r.bool("italic") == true || r.text("font") != nil {
                let size = CGFloat(r.number("size") ?? node.number("size") ?? 17)
                var f: Font = r.text("font").map { Font.custom(fontName($0), size: size) } ?? .system(size: size)
                if let w { f = f.weight(w) }
                if r.bool("italic") == true { f = f.italic() }
                piece.font = f
            }
            if r.bool("underline") == true { piece.underlineStyle = .single }
            if struck || r.bool("strike") == true { piece.strikethroughStyle = .single }
            if let c = color(r.text("color")) { piece.foregroundColor = c }
            if let b = color(r.text("background")) { piece.backgroundColor = b }
            // onClick: the run answers a click, inside the line, in the
            // text's colour unless it has its own.
            if r.events.contains("onClick") {
                piece.link = URL(string: "damn-span:\(r.id)")
                if r.text("color") == nil { piece.foregroundColor = color(node.text("color")) ?? role("text") ?? .primary }
            }
            out += piece
        }
        return out
    }

    private var textFont: Font {
        let size = CGFloat(node.number("size") ?? 17)
        let weight: Font.Weight = {
            guard let w = node.number("weight") else { return node.bool("bold") == true ? .bold : .regular }
            let all: [Font.Weight] = [.ultraLight, .thin, .light, .regular, .medium, .semibold, .bold, .heavy, .black]
            return all[max(0, min(8, Int((w / 100).rounded()) - 1))]
        }()
        let asked = node.text("font")
        let family = (asked == "heading" ? (appTheme.headingFont ?? appTheme.font) : asked == "body" || asked == nil ? appTheme.font : asked).map(fontName)
        var font: Font = family.map { .custom($0, size: size).weight(weight) } ?? .system(size: size, weight: weight)
        // A variable font draws at its weight by its `wght` axis.
        let asWeight: CGFloat? = node.number("weight") ?? (node.bool("bold") == true ? 700 : nil)
        if let f = family, let w = asWeight, let v = varied(f, size: size, weight: w) { font = v }
        if node.bool("tabular") == true { font = font.monospacedDigit() }
        return font
    }

    /// lineHeight (a multiple of the size) as the gap SwiftUI adds between lines.
    private var lineGap: CGFloat {
        guard let h = node.number("lineHeight") else { return 0 }
        let size = node.number("size") ?? 17
        return CGFloat(max(0, (h - 1.2) * size))
    }

    @ViewBuilder private var content: some View {
        let spacing = node.number("spacing") ?? 8
        switch node.type {
        case "Text":
            Text(spans)
                .font(textFont)
                .kerning(CGFloat(node.number("letterSpacing") ?? 0))
                .lineSpacing(lineGap)
                .multilineTextAlignment(node.text("align") == "center" ? .center : node.text("align") == "end" ? .trailing : .leading)
                // lines: the most lines it takes; the rest ends in "…".
                .lineLimit(node.number("lines").map { max(1, Int($0)) })
                .truncationMode(.tail)
                // The theme's text colour, where the view gives none of its own.
                .modifier(Tint(color: node.text("color") == nil ? role("text") : nil))
                .environment(\.openURL, OpenURLAction { url in
                    guard url.scheme == "damn-span" else { return .systemAction }
                    if let run = node.children.first(where: { url.absoluteString == "damn-span:\($0.id)" }) { screen.send(run, "onClick") }
                    return .handled
                })
        // A link: to a screen (its onClick runs nav.go), or a web address,
        // which the system opens.
        case "Link":
            if let to = node.text("to"), to.range(of: "^[a-zA-Z][a-zA-Z0-9+.-]*:", options: .regularExpression) != nil, let url = URL(string: to) {
                SwiftUI.Link(destination: url) { linkLabel }
                    .tint(role("primary"))
            } else {
                Button { screen.send(node, "onClick") } label: { linkLabel }
                    .buttonStyle(.plain)
                    .accessibilityRemoveTraits(.isButton)
                    .accessibilityAddTraits(.isLink)
            }
        case "Button" where ownFill:
            // Its own colour (and colours under the pointer and while
            // pressed), drawn by the button rather than a box behind it.
            Button { screen.send(node, "onClick") } label: { buttonLabel }
                .buttonStyle(FilledStyle(
                    fill: color(node.text("background")) ?? node.text("variant").flatMap { role($0) ?? variantColour($0) } ?? role("primary") ?? .accentColor,
                    hover: color(node.text("hoverBackground")),
                    press: color(node.text("pressedBackground")),
                    text: color(node.text("color")) ?? .white,
                    hoverText: color(node.text("hoverColor")),
                    radii: corners(node.text("radius")) ?? corners(appTheme.radius.map { String($0) }) ?? [20, 20, 20, 20],
                    pad: node.text("padding").map { sides($0) } ?? EdgeInsets(top: 10, leading: 20, bottom: 10, trailing: 20),
                    width: node.number("width"),
                    height: node.number("height"),
                    minWidth: node.number("minWidth"),
                    minHeight: node.number("minHeight"),
                    fillsWidth: fillsWidth,
                    fillsHeight: fillsHeight
                ))
                .disabled(node.bool("enabled") == false || !node.events.contains("onClick"))
        case "Button":
            Button { screen.send(node, "onClick") } label: { buttonLabel }
                .buttonStyle(.borderedProminent)
                // variant="danger": the theme's role for its colour.
                .tint(node.text("variant").flatMap { role($0) ?? variantColour($0) } ?? role("primary"))
                .buttonBorderShape(appTheme.radius.map { .roundedRectangle(radius: $0) } ?? .automatic)
                .disabled(node.bool("enabled") == false || !node.events.contains("onClick"))
        case "TextField":
            Group {
                // secure: what's typed is hidden (a password).
                if node.bool("secure") == true {
                    SecureField(node.text("placeholder") ?? "", text: fieldText(node, screen))
                } else {
                    TextField(node.text("placeholder") ?? "", text: fieldText(node, screen))
                }
            }
            .textFieldStyle(.roundedBorder)
            .modifier(Autofill(kind: node.text("autocomplete")))
            // problem: what's wrong with what was typed, for VoiceOver.
            // note: the hint under it, while nothing's wrong.
            .accessibilityHint(node.text("problem") ?? node.text("note") ?? "")
            .font(typeFont)
            .kerning(CGFloat(node.number("letterSpacing") ?? 0))
            .modifier(KeyboardKind(kind: node.text("keyboard")))
            .onSubmit { screen.send(node, "onSubmit", text: node.text("value") ?? "") }
        case "Checkbox":
            let on = node.bool("checked") == true
            Button {
                screen.send(node, "onChange", on ? "false" : "true")
            } label: {
                HStack {
                    // color: the box's; the label keeps the text's.
                    Image(systemName: on ? "checkmark.square.fill" : "square")
                        .foregroundStyle(color(node.text("color")) ?? (on ? role("primary") : nil) ?? role("text") ?? .primary)
                    Text(node.text("label") ?? "").foregroundStyle(role("text") ?? .primary)
                }
            }
            .font(typeFont)
            .buttonStyle(.plain)
        case "Switch":
            Toggle(
                node.text("label") ?? "",
                isOn: Binding(get: { node.bool("on") == true }, set: { screen.send(node, "onChange", $0 ? "true" : "false") })
            )
        case "Picker":
            // A menu of its options: the system's own picker.
            let opts: [String] = { if case .list(let l) = node.args["options"] ?? .null { return l.compactMap { $0.text } } else { return [] } }()
            // Its label shown above it, as on the other targets (and said with it to VoiceOver).
            VStack(alignment: .leading, spacing: 4) {
                if let label = node.text("label") {
                    Text(label).font(node.number("size").map { .system(size: $0) } ?? .subheadline).foregroundStyle(.secondary).accessibilityHidden(true)
                }
                Picker(
                    node.text("label") ?? "",
                    selection: Binding(get: { node.text("value") ?? "" }, set: { screen.send(node, "onChange", text: $0) })
                ) {
                    ForEach(opts, id: \.self) { Text($0).tag($0) }
                }
                .pickerStyle(.menu)
                .labelsHidden()
                .font(typeFont)
            }
        case "Slider":
            let range = (node.args["min"]?.number ?? 0)...(max(node.args["max"]?.number ?? 1, (node.args["min"]?.number ?? 0) + 0.0001))
            // Rounded to the step here: SwiftUI's own `step` draws a mark for each.
            let step = node.args["step"]?.number ?? 0
            Slider(value: Binding(
                get: { node.args["value"]?.number ?? 0 },
                set: { v in
                    let at = step > 0 ? min(range.upperBound, range.lowerBound + ((v - range.lowerBound) / step).rounded() * step) : v
                    screen.send(node, "onChange", String((at * 1e9).rounded() / 1e9))
                }
            ), in: range)
            .tint(color(node.text("color")) ?? role("primary"))
        case "Svg":
            SvgView(
                layers: svgLayers,
                viewBox: node.text("viewBox"),
                width: node.number("width"),
                height: node.number("height"),
                stretch: node.bool("stretch") == true
            )
        case "Image":
            let src = node.text("src") ?? node.values.first ?? ""
            if src.hasPrefix("http://") || src.hasPrefix("https://") {
                AsyncImage(url: URL(string: src)) { image in
                    fitted(image, node.text("fit"))
                } placeholder: {
                    ProgressView()
                }
            } else if let picture = bundled(src) {
                fitted(picture, node.text("fit"))
            }
        case "Video":
            VideoBox(node: node, screen: screen)
        #if os(macOS)
        case "CameraView":
            CameraBox(camera: Int(node.number("camera") ?? -1), mirrored: node.bool("mirrored") != false, fit: node.text("fit"))
        #endif
        case "Spacer":
            if let size = node.number("size") { Spacer().frame(width: size, height: size) } else { Spacer() }
        case "Row":
            Flex(row: true, spacing: spacing, align: node.text("align") ?? "center", justify: node.text("justify") ?? "start", wrap: node.bool("wrap") == true, fill: true, tall: max(0, CGFloat(max(node.number("minHeight") ?? 0, node.number("height") ?? 0)) - sides(node.text("padding")).top - sides(node.text("padding")).bottom)) { kids }
        case "Grid":
            let n = max(1, Int((node.number("columns") ?? 1).rounded()))
            let a: HorizontalAlignment = .leading
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: spacing, alignment: .topLeading), count: n), alignment: a, spacing: spacing) { kids }
        case "Stack":
            // A Stack with a Sheet takes the width it's offered, for the sheet.
            Pinned(fill: fillsWidth || node.children.contains { $0.type == "Sheet" }) { kids }
        case "ScrollView":
            if node.bool("horizontal") == true {
                ScrollView(.horizontal, showsIndicators: false) { HStack(spacing: spacing) { kids }.modifier(ToldScroll(node: node, screen: screen, across: true)) }
                    .coordinateSpace(name: "scroll-\(node.id)")
            } else {
                Seeking(screen) {
                    ScrollView { VStack(alignment: .leading, spacing: spacing) { kids }.environment(\.scrolling, true).modifier(ToldScroll(node: node, screen: screen, across: false)) }
                        .coordinateSpace(name: "scroll-\(node.id)")
                }
            }
        case "ListView":
            // Only the rows on screen are drawn; inside the screen (which
            // scrolls) the list scrolls with it.
            if scrolling {
                LazyVStack(alignment: .leading, spacing: spacing) { kids }
            } else {
                Seeking(screen) { ScrollView { LazyVStack(alignment: .leading, spacing: spacing) { kids }.environment(\.scrolling, true) } }
            }
        case "Float":
            // Drawn where it floats, not here (the core says when it can't).
            EmptyView()
        case "Sheet":
            SheetView(node: node, screen: screen) {
                VStack(alignment: .leading, spacing: CGFloat(node.number("spacing") ?? 8)) { kids }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(EdgeInsets(top: 0, leading: 16, bottom: 16, trailing: 16))
            }
        case "Card":
            VStack(alignment: .leading, spacing: spacing) { kids }
                // Its own padding, unless it's given one: part of the card, so
                // it answers a click too.
                .padding(node.text("padding") == nil ? EdgeInsets(top: 12, leading: 12, bottom: 12, trailing: 12) : sides(node.text("padding")))
                // As tall as it's asked to be, all of it answering a click.
                .frame(maxWidth: .infinity,
                       minHeight: node.number("height") ?? node.number("minHeight"),
                       maxHeight: node.number("height") ?? (fillsHeight ? .infinity : nil), alignment: .topLeading)
                // A light grey card, unless it gives its own background.
                .background(roundedShape(corners(node.text("radius")) ?? [12, 12, 12, 12]).fill(node.text("background") == nil ? Color.gray.opacity(0.12) : .clear))
                .contentShape(Rectangle())
                .onTapGesture { screen.send(node, "onClick") }
                // The keyboard reaches a card that opens; Return or Space opens it.
                .focusable(node.events.contains("onClick"))
                .onKeyPress(keys: [.return, .space]) { _ in
                    guard node.events.contains("onClick") else { return .ignored }
                    screen.send(node, "onClick")
                    return .handled
                }
                // A card that answers a click is a button for VoiceOver and the keyboard.
                .accessibilityElement(children: node.events.contains("onClick") ? .combine : .contain)
                .accessibilityAddTraits(node.events.contains("onClick") ? .isButton : [])
                .accessibilityAction { screen.send(node, "onClick") }
        case "Screen":
            NavigationStack {
                Seeking(screen) {
                    ScrollView {
                        // Its padding is its views' (16 by default), not around its bar.
                        LazyVStack(alignment: .leading, spacing: 12) { kids }
                            .padding(node.text("padding") == nil ? EdgeInsets(top: 16, leading: 16, bottom: 16, trailing: 16) : sides(node.text("padding")))
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .environment(\.scrolling, true)
                    }
                }
                .navigationTitle(node.text("title") ?? "")
                // showTitle={false}: the title names the app, with no bar.
                .titleBar(node.bool("showTitle") != false)
            }
        case "Column":
            if node.text("align") == nil && node.text("justify") == nil && !node.children.contains(where: { $0.number("grow") != nil }) {
                VStack(alignment: .leading, spacing: spacing) { kids }
            } else {
                Flex(row: false, spacing: spacing, align: node.text("align") ?? "start", justify: node.text("justify") ?? "start", wrap: false, fill: node.number("height") != nil || node.number("grow") != nil) { kids }
            }
        default:
            // Any view this host doesn't know: its children in a column.
            VStack(alignment: .leading, spacing: spacing) { kids }
        }
    }

    /// An Svg's fill: its own, none, or (with no line either) the text colour.
    /// An Svg's layers: its own path, or each of `paths` (a record of a path
    /// and how it's drawn: stroke, strokeWidth, fill, dash), in order.
    private var svgLayers: [SvgLayer] {
        let text: Color = color(node.text("color")) ?? role("text") ?? .primary
        func layer(_ r: [String: Value]) -> SvgLayer {
            let line = color(r["stroke"]?.text)
            let fill: Color? = r["fill"]?.text == "none" ? nil : color(r["fill"]?.text) ?? (line == nil ? text : nil)
            let dash: [CGFloat] = (r["dash"]?.text ?? "").split(whereSeparator: { $0 == " " || $0 == "," }).compactMap { Double($0) }.map { CGFloat($0) }
            return SvgLayer(d: r["path"]?.text ?? "", stroke: line, fill: fill, lineWidth: r["strokeWidth"]?.number.map { CGFloat($0) } ?? 1, dash: dash)
        }
        if case .list(let rs) = node.args["paths"] ?? .null {
            return rs.compactMap { if case .record(let r) = $0 { return layer(r) } else { return nil } }
        }
        return [layer(node.args)]
    }

    /// A Text sits at its `align` in a frame wider than it; other views in the middle.
    private var frameAlignment: Alignment {
        guard node.type == "Text" else { return .center }
        switch node.text("align") {
        case "center": return .center
        case "end": return .trailing
        default: return .leading
        }
    }

    private var access: Access {
        // A Sheet's description names its handle instead.
        Access(description: node.type == "Sheet" ? nil : node.text("description"), pressed: node.bool("pressed"), expanded: node.bool("expanded"), heading: ["Text", "Button", "Card"].contains(node.type) ? node.number("heading") : nil)
    }

    /// A Button that paints its own colour: a plain background, or colours
    /// under the pointer and while pressed.
    private var ownFill: Bool {
        guard node.type == "Button" else { return false }
        if let b = node.text("background") {
            let p = paintOf(b)
            return p.color != nil && p.gradient == nil && p.dots == nil
        }
        if node.text("hoverBackground") != nil || node.text("pressedBackground") != nil { return true }
        // A size of its own is the button's, not a box's around it.
        return ["padding", "width", "height", "minWidth", "minHeight"].contains { node.args[$0] != nil } || fillsWidth || fillsHeight
    }

    /// The ring the keyboard's focus draws: focusRing ("3 #2e7d32", or
    /// "none"), else the theme's focus colour (or primary) and focusWidth.
    private var ring: Ring? {
        let focusable = ["Button", "Link", "TextField"].contains(node.type) || (node.type == "Card" && node.events.contains("onClick"))
        guard focusable else { return nil }
        let own = node.text("focusRing")?.trimmingCharacters(in: .whitespaces) ?? ""
        if own == "none" { return nil }
        var width = appTheme.light?["focusWidth"]?.number ?? appTheme.dark?["focusWidth"]?.number ?? 2
        var paint: Color? = nil
        if !own.isEmpty {
            let parts = own.split(whereSeparator: { $0 == " " }).map(String.init)
            if let n = Double(parts[0]) { width = n; if parts.count > 1 { paint = color(parts[1]) } } else { paint = color(parts[0]) }
        }
        guard width > 0 else { return nil }
        let radius = corners(node.text("radius"))?.max() ?? (node.type == "Button" ? CGFloat(appTheme.radius ?? 20) : node.type == "Card" ? 12 : 4)
        return Ring(width: CGFloat(width), color: paint ?? role("focus") ?? role("primary") ?? .accentColor, radius: radius)
    }

    private func styled<V: View>(_ v: V) -> some View {
        v.modifier(RingIf(ring: ring)).modifier(AnchorId(name: node.text("anchor"))).padding(node.type == "Screen" || node.type == "Card" || ownFill ? EdgeInsets() : sides(node.text("padding")))
            // A Sheet's height is how tall it opens, not its frame.
            .frame(width: node.number("width"), height: node.type == "Sheet" ? nil : node.number("height"), alignment: frameAlignment)
            .frame(minWidth: node.number("minWidth"), maxWidth: node.number("maxWidth") ?? (fillsWidth && node.number("width") == nil ? .infinity : nil),
                   minHeight: node.number("minHeight"), maxHeight: node.number("maxHeight") ?? (fillsHeight && node.number("height") == nil ? .infinity : nil),
                   alignment: .topLeading)
            .modifier(Decor(
                background: ownFill ? nil : node.text("background"),
                hoverBackground: ownFill ? nil : node.text("hoverBackground"),
                pressedBackground: ownFill ? nil : node.text("pressedBackground"),
                tint: ownFill || node.type == "Checkbox" || node.type == "Slider" ? nil : color(node.text("color")),
                hoverTint: ownFill ? nil : color(node.text("hoverColor")),
                radii: ownFill || node.type == "Sheet" ? [0, 0, 0, 0] : corners(node.text("radius")) ?? [0, 0, 0, 0],
                lineRadii: node.type == "Button" ? corners(node.text("radius")) ?? corners(appTheme.radius.map { String($0) }) ?? [20, 20, 20, 20] : nil,
                line: line(node.text("border")),
                shadows: shadowsOf(node.text("shadow"))
            ))
            .opacity(Double(min(1, max(0, node.number("opacity") ?? 1))))
            .modifier(Pointer(name: node.text("cursor")))
            .modifier(access)
            // animate={true}: its size, padding and colours glide when they change.
            .animation(node.bool("animate") == true ? .easeOut(duration: 0.25) : nil, value: looks)
            .modifier(Appear(how: node.text("transition") ?? ""))
            .modifier(LayoutReport(node: node, screen: screen))
            .modifier(AppearReport(node: node, screen: screen))
            .modifier(DropReport(node: node, screen: screen, radius: corners(node.text("radius"))?.max() ?? 8))
            // What its Row, Column or Stack reads: its share of the room, its pins.
            .layoutValue(key: GrowKey.self, value: node.number("grow") ?? (parent.fill ? 1 : 0))
            .layoutValue(key: LeastKey.self, value: [CGFloat(node.number("minWidth") ?? 0), CGFloat(node.number("minHeight") ?? 0)])
            // A Sheet covers its whole Stack (and draws its panel at the bottom).
            .layoutValue(key: PinKey.self, value: node.type == "Sheet" ? [0, 0, 0, 0] : [node.number("top"), node.number("left"), node.number("right"), node.number("bottom")])
    }

    /// border="1 #e4e4e7": its width, then its colour (a colour alone: 1 wide).
    private func line(_ b: String?) -> (CGFloat, Color)? {
        guard let parts = b?.split(separator: " ").map(String.init), let first = parts.first else { return nil }
        if let w = Double(first) {
            return (CGFloat(w), color(parts.count > 1 ? parts[1] : "#000000") ?? .black)
        }
        return (1, color(first) ?? .black)
    }

    /// What animate={true} watches: the attributes that glide.
    private var looks: String {
        ["width", "height", "padding", "background", "color"].map { node.args[$0].map { "\($0)" } ?? "" }.joined(separator: "|")
    }
}

/// onAppear: once, when the view is first shown (not each time it scrolls
/// back in a long list).
struct AppearReport: ViewModifier {
    let node: Node
    let screen: Screen
    @State private var told = false

    func body(content: Content) -> some View {
        if node.events.contains("onAppear") {
            content.onAppear {
                guard !told else { return }
                told = true
                screen.send(node, "onAppear")
            }
        } else {
            content
        }
    }
}

/// onLayout: the view's size after layout, `{width, height}` in points,
/// each time it changes.
struct LayoutReport: ViewModifier {
    let node: Node
    let screen: Screen

    func body(content: Content) -> some View {
        if node.events.contains("onLayout") {
            content.background(GeometryReader { g in
                Color.clear
                    .onAppear { report(g.size) }
                    .onChange(of: g.size) { _, s in report(s) }
            })
        } else {
            content
        }
    }

    private func report(_ s: CGSize) {
        screen.send(node, "onLayout", "{\"width\":\((s.width * 2).rounded() / 2),\"height\":\((s.height * 2).rounded() / 2)}")
    }
}

/// onDrop, in a Mac app: files dragged from Finder onto the view, with a
/// ring while they're over it. The core gets their paths and makes the files.
struct DropReport: ViewModifier {
    let node: Node
    let screen: Screen
    let radius: CGFloat
    @State private var over = false

    func body(content: Content) -> some View {
        #if os(macOS)
        if node.events.contains("onDrop") {
            content
                .contentShape(Rectangle())
                .overlay {
                    if over { RoundedRectangle(cornerRadius: radius).strokeBorder(role("primary") ?? .accentColor, lineWidth: 2).allowsHitTesting(false) }
                }
                .dropDestination(for: URL.self) { urls, _ in
                    let paths = urls.filter(\.isFileURL).map(\.path)
                    guard !paths.isEmpty, let d = try? JSONSerialization.data(withJSONObject: ["paths": paths, "read": node.bool("readFiles") != false]), let json = String(data: d, encoding: .utf8) else { return false }
                    screen.send(node, "onDrop", json)
                    return true
                } isTargeted: { over = $0 }
        } else {
            content
        }
        #else
        content
        #endif
    }
}

/// keyboard="number": the phone's keyboard for a text field.
/// A TextField's text, with what's typed past its maxLength left out.
@MainActor func fieldText(_ node: Node, _ screen: Screen) -> Binding<String> {
    Binding(get: { node.text("value") ?? "" }, set: { t in
        let most = node.number("maxLength").map { Int($0) }
        screen.send(node, "onChange", text: most.map { String(t.prefix(max(0, $0))) } ?? t)
    })
}

/// autocomplete="postal-code": what the system may fill in.
struct Autofill: ViewModifier {
    let kind: String?
    func body(content: Content) -> some View {
        #if os(iOS)
        content.textContentType({
            switch kind {
            case "postal-code": return .postalCode
            case "email": return .emailAddress
            case "name": return .name
            case "tel": return .telephoneNumber
            case "one-time-code": return .oneTimeCode
            case "street-address": return .fullStreetAddress
            case "username": return .username
            case "new-password": return .newPassword
            case "current-password": return .password
            default: return nil
            }
        }())
        #else
        content
        #endif
    }
}

struct KeyboardKind: ViewModifier {
    let kind: String?
    func body(content: Content) -> some View {
        #if os(iOS)
        switch kind {
        case "number": content.keyboardType(.numberPad)
        case "decimal": content.keyboardType(.decimalPad)
        case "email": content.keyboardType(.emailAddress).textInputAutocapitalization(.never)
        case "phone": content.keyboardType(.phonePad)
        case "url": content.keyboardType(.URL).textInputAutocapitalization(.never)
        default: content
        }
        #else
        content
        #endif
    }
}

/// The ring the keyboard's focus draws, inside the view (so a rounded parent
/// doesn't cut it), in place of the system's own.
struct Ring {
    let width: CGFloat
    let color: Color
    let radius: CGFloat
}

struct RingIf: ViewModifier {
    let ring: Ring?
    @FocusState private var focused: Bool

    func body(content: Content) -> some View {
        if let ring {
            content
                .focused($focused)
                .focusEffectDisabled()
                .overlay(RoundedRectangle(cornerRadius: ring.radius).strokeBorder(focused ? ring.color : .clear, lineWidth: ring.width).allowsHitTesting(false))
        } else {
            content
        }
    }
}

/// A button in its own colour, with its colours under the pointer and while
/// pressed (or a little lighter and darker without them).
struct FilledStyle: ButtonStyle {
    let fill: Color
    let hover: Color?
    let press: Color?
    let text: Color
    let hoverText: Color?
    let radii: [CGFloat]
    /// The button's own size: its padding, and the room its colour fills.
    let pad: EdgeInsets
    let width: CGFloat?
    let height: CGFloat?
    let minWidth: CGFloat?
    let minHeight: CGFloat?
    let fillsWidth: Bool
    let fillsHeight: Bool

    func makeBody(configuration: Configuration) -> some View {
        FilledBody(style: self, configuration: configuration)
    }

    struct FilledBody: View {
        let style: FilledStyle
        let configuration: ButtonStyleConfiguration
        @State private var over = false
        @Environment(\.isEnabled) private var enabled

        var body: some View {
            let pressed = configuration.isPressed
            let base = pressed ? (style.press ?? (over ? style.hover : nil) ?? style.fill) : over ? (style.hover ?? style.fill) : style.fill
            let shade = (pressed && style.press == nil) ? 0.9 : (over && !pressed && style.hover == nil) ? 1.1 : 1.0
            configuration.label
                .foregroundStyle(over ? (style.hoverText ?? style.text) : style.text)
                .padding(style.pad)
                .frame(width: style.width, height: style.height)
                .frame(minWidth: style.minWidth, maxWidth: style.fillsWidth && style.width == nil ? .infinity : nil,
                       minHeight: style.minHeight, maxHeight: style.fillsHeight && style.height == nil ? .infinity : nil)
                .background(roundedShape(style.radii).fill(base).brightness(shade - 1))
                .contentShape(roundedShape(style.radii))
                .opacity(enabled ? 1 : 0.38)
                .onHover { over = $0 }
        }
    }
}

/// A view's background with rounded corners, a line around it and a shadow under it.
struct Decor: ViewModifier {
    let background: String?
    let hoverBackground: String?
    let pressedBackground: String?
    let tint: Color?
    let hoverTint: Color?
    let radii: [CGFloat]
    /// The border's corners, where the view rounds its own (a Button).
    var lineRadii: [CGFloat]? = nil
    let line: (CGFloat, Color)?
    let shadows: [SoftShadow]
    @State private var over = false
    @State private var down = false

    /// What it paints now: its background, or the one under the mouse or while pressed.
    private var paint: ViewPaint {
        if down, let p = pressedBackground { return paintOf(p) }
        if over, let h = hoverBackground { return paintOf(h) }
        return paintOf(background)
    }
    private var watches: Bool { hoverBackground != nil || pressedBackground != nil || hoverTint != nil }
    private var shownTint: Color? { over ? (hoverTint ?? tint) : tint }

    func body(content: Content) -> some View {
        let p = paint
        let outer = shadows.filter { !$0.inset }
        let inner = shadows.filter { $0.inset }
        let shape = roundedShape(radii)
        return content
            .modifier(Tint(color: shownTint))
            // Rounded corners clip what's inside (a picture, a game).
            .clipShape(Corners(radii: radii))
            .background(
                ZStack {
                    // Each shadow under it; one with a spread is its shape
                    // grown by it, blurred. (A CSS blur is twice SwiftUI's radius.)
                    ForEach(Array(outer.enumerated()), id: \.offset) { _, sh in
                        if sh.spread != 0 {
                            roundedShape(radii, grow: sh.spread).fill(sh.color)
                                .padding(-sh.spread).offset(x: sh.x, y: sh.y).blur(radius: sh.blur / 2)
                        } else {
                            shape.fill(p.color ?? .clear).shadow(color: sh.color, radius: sh.blur / 2, x: sh.x, y: sh.y)
                        }
                    }
                    shape.fill(p.color ?? .clear)
                    if let g = p.gradient { shape.fill(g) }
                    if let d = p.dots { DotsView(dots: d).clipShape(shape) }
                }
            )
            // An inset shadow: a ring inside the edge, as wide as its spread.
            .overlay(ZStack {
                ForEach(Array(inner.enumerated()), id: \.offset) { _, sh in
                    shape.strokeBorder(sh.color, lineWidth: max(1, sh.spread)).blur(radius: sh.blur / 2).clipShape(shape)
                }
            })
            .overlay(roundedShape(lineRadii ?? radii).stroke(line?.1 ?? .clear, lineWidth: line?.0 ?? 0).allowsHitTesting(false))
            .onHover { inside in if watches { over = inside; if !inside { down = false } } }
            .modifier(PressWatch(on: pressedBackground != nil, down: $down))
    }
}

/// Whether the view is being pressed, for one with a pressedBackground only:
/// on a see-through view the gesture kept the mouse from a Slider in it.
struct PressWatch: ViewModifier {
    let on: Bool
    @Binding var down: Bool

    @ViewBuilder func body(content: Content) -> some View {
        if on {
            content.simultaneousGesture(
                DragGesture(minimumDistance: 0)
                    .onChanged { _ in down = true }
                    .onEnded { _ in down = false }
            )
        } else {
            content
        }
    }
}

/// shadow={n} (0 to 4, how high it floats) or "0 1 2 #0F1E33/6, 0 8 24
/// #0F1E33/8": several, each across, down, blur (as on the web), spread,
/// colour, and `inset` for one inside it.
struct SoftShadow {
    let x: CGFloat
    let y: CGFloat
    let blur: CGFloat
    var spread: CGFloat = 0
    var inset = false
    let color: Color
}

func shadowsOf(_ v: String?) -> [SoftShadow] {
    guard let v = v?.trimmingCharacters(in: .whitespaces), !v.isEmpty else { return [] }
    if let k = Double(v) {
        let lift = CGFloat(min(4, max(0, k)))
        return lift > 0 ? [SoftShadow(x: 0, y: lift, blur: lift * 3, color: .black.opacity(0.08 + Double(lift) * 0.03))] : []
    }
    // Split at the commas outside brackets.
    var layers: [String] = [], cur = "", depth = 0
    for ch in v {
        if ch == "(" { depth += 1 }
        if ch == ")" { depth -= 1 }
        if ch == "," && depth == 0 { layers.append(cur); cur = "" } else { cur.append(ch) }
    }
    layers.append(cur)
    return layers.compactMap { layer in
        var parts = layer.split(whereSeparator: { $0 == " " }).map(String.init)
        let inset = parts.contains("inset")
        parts.removeAll { $0 == "inset" }
        var nums: [CGFloat] = []
        while let first = parts.first, let n = Double(first) {
            nums.append(CGFloat(n))
            parts.removeFirst()
        }
        if nums.isEmpty { return nil }
        let shade = color(parts.joined(separator: " ")) ?? .black.opacity(0.2)
        switch nums.count {
        case 1: return SoftShadow(x: 0, y: 0, blur: nums[0], inset: inset, color: shade)
        case 2: return SoftShadow(x: 0, y: nums[0], blur: nums[1], inset: inset, color: shade)
        default: return SoftShadow(x: nums[0], y: nums[1], blur: nums[2], spread: nums.count > 3 ? nums[3] : 0, inset: inset, color: shade)
        }
    }
}

/// A grid of dots: their colour, how far apart, how big, a colour under them.
struct Dots {
    let color: Color
    let gap: CGFloat
    let size: CGFloat
    let under: Color?
}

/// What a background paints: a colour, a gradient, or dots.
struct ViewPaint {
    var color: Color? = nil
    var gradient: LinearGradient? = nil
    var dots: Dots? = nil
}

/// A call's arguments, split at the commas outside brackets.
func argsOf(_ t: String) -> [String] {
    var out: [String] = []
    var depth = 0
    var cur = ""
    for ch in t {
        if ch == "(" { depth += 1 }
        if ch == ")" { depth -= 1 }
        if ch == "," && depth == 0 {
            out.append(cur.trimmingCharacters(in: .whitespaces))
            cur = ""
        } else {
            cur.append(ch)
        }
    }
    let last = cur.trimmingCharacters(in: .whitespaces)
    if !last.isEmpty { out.append(last) }
    return out
}

/// background="gradient(180, #f6f1e7, #efe7d6)" (its angle, as on the web:
/// 180 goes down, then its colours) or "dots(#d6cfc0, 16, 1.5)"; else a colour.
func paintOf(_ v: String?) -> ViewPaint {
    guard let v = v?.trimmingCharacters(in: .whitespaces) else { return ViewPaint() }
    let isGradient = v.hasPrefix("gradient(") && v.hasSuffix(")")
    let isDots = v.hasPrefix("dots(") && v.hasSuffix(")")
    if !isGradient && !isDots { return ViewPaint(color: color(v)) }
    let inner = String(v[v.index(after: v.firstIndex(of: "(")!)..<v.index(before: v.endIndex)])
    let xs = argsOf(inner)
    if isGradient {
        let angle = xs.first.flatMap { Double($0) }
        var stops: [Color] = (angle == nil ? xs : Array(xs.dropFirst())).map { color($0) ?? .clear }
        if stops.count < 2 { stops += stops }
        let t = (angle ?? 180) * .pi / 180
        let dx = CGFloat(sin(t)) / 2
        let dy = CGFloat(-cos(t)) / 2
        let start = UnitPoint(x: 0.5 - dx, y: 0.5 - dy)
        let end = UnitPoint(x: 0.5 + dx, y: 0.5 + dy)
        return ViewPaint(gradient: LinearGradient(colors: stops, startPoint: start, endPoint: end))
    }
    let dotColor = xs.first.flatMap { color($0) } ?? .black.opacity(0.2)
    let gap = CGFloat(xs.count > 1 ? Double(xs[1]) ?? 16 : 16)
    let size = CGFloat(xs.count > 2 ? Double(xs[2]) ?? 1 : 1)
    let under = xs.count > 3 ? color(xs[3]) : nil
    return ViewPaint(dots: Dots(color: dotColor, gap: gap, size: size, under: under))
}

/// Dots drawn behind a view, one in the middle of each cell, as on the web.
struct DotsView: View {
    let dots: Dots
    var body: some View {
        Canvas { ctx, size in
            if let u = dots.under { ctx.fill(Path(CGRect(origin: .zero, size: size)), with: .color(u)) }
            var y = dots.gap / 2
            while y < size.height + dots.gap {
                var x = dots.gap / 2
                while x < size.width + dots.gap {
                    let r = CGRect(x: x - dots.size, y: y - dots.size, width: dots.size * 2, height: dots.size * 2)
                    ctx.fill(Path(ellipseIn: r), with: .color(dots.color))
                    x += dots.gap
                }
                y += dots.gap
            }
        }
    }
}

/// The view's rounded corners to clip to, or (no radius) nothing clipped.
struct Corners: Shape {
    let radii: [CGFloat]
    func path(in rect: CGRect) -> Path {
        radii.contains { $0 > 0 } ? roundedShape(radii).path(in: rect) : Path(rect.insetBy(dx: -100_000, dy: -100_000))
    }
}

/// What a screen reader says: description (an icon-only button), a toggle's
/// pressed, an opening thing's expanded, and heading={1..6}.
struct Access: ViewModifier {
    let description: String?
    let pressed: Bool?
    let expanded: Bool?
    let heading: CGFloat?

    func body(content: Content) -> some View {
        let level: AccessibilityHeadingLevel = {
            switch Int((heading ?? 0).rounded()) {
            case 1: return .h1
            case 2: return .h2
            case 3: return .h3
            case 4: return .h4
            case 5: return .h5
            default: return .h6
            }
        }()
        let value: String? = pressed.map { $0 ? "on" : "off" } ?? expanded.map { $0 ? "expanded" : "collapsed" }
        content
            .given(description) { v, d in v.accessibilityLabel(Text(d)) }
            .given(value) { v, s in v.accessibilityValue(Text(s)) }
            .given(heading) { v, _ in v.accessibilityAddTraits(.isHeader).accessibilityHeading(level) }
            .given(pressed == true ? true : nil) { v, _ in v.accessibilityAddTraits(.isSelected) }
    }
}

extension View {
    /// The view changed by `apply` when there's a value, else as it is.
    @ViewBuilder func given<T, R: View>(_ value: T?, _ apply: (Self, T) -> R) -> some View {
        if let v = value { apply(self, v) } else { self }
    }
}

/// A Video: the system's player, without its controls unless asked. Where
/// its width or height isn't given, it keeps the video's shape.
struct VideoBox: View {
    let node: Node
    let screen: Screen
    @State private var shape: CGFloat = 16 / 9

    var body: some View {
        // (With no ratio given, SwiftUI takes the player's own, a square.)
        let given = node.number("width").flatMap { w in node.number("height").flatMap { h in w > 0 && h > 0 ? w / h : nil } }
        VideoSurface(node: node, screen: screen, shaped: { shape = $0 })
            .aspectRatio(given ?? shape, contentMode: .fit)
    }
}

#if os(iOS)
struct VideoSurface: UIViewControllerRepresentable {
    let node: Node
    let screen: Screen
    let shaped: (CGFloat) -> Void

    func makeCoordinator() -> VideoPlayback { VideoPlayback() }
    func makeUIViewController(context: Context) -> AVPlayerViewController {
        let v = AVPlayerViewController()
        v.player = context.coordinator.player
        return v
    }
    func updateUIViewController(_ v: AVPlayerViewController, context: Context) {
        v.showsPlaybackControls = node.bool("controls") == true
        v.videoGravity = videoGravity(node.text("fit"))
        context.coordinator.draw(node, screen, shaped)
    }
    static func dismantleUIViewController(_ v: AVPlayerViewController, coordinator: VideoPlayback) { coordinator.close() }
}
#else
struct VideoSurface: NSViewRepresentable {
    let node: Node
    let screen: Screen
    let shaped: (CGFloat) -> Void

    func makeCoordinator() -> VideoPlayback { VideoPlayback() }
    func makeNSView(context: Context) -> AVPlayerView {
        let v = AVPlayerView()
        v.player = context.coordinator.player
        return v
    }
    func updateNSView(_ v: AVPlayerView, context: Context) {
        v.controlsStyle = node.bool("controls") == true ? .inline : .none
        v.videoGravity = videoGravity(node.text("fit"))
        context.coordinator.draw(node, screen, shaped)
    }
    static func dismantleNSView(_ v: AVPlayerView, coordinator: VideoPlayback) { coordinator.close() }
}
#endif

func videoGravity(_ fit: String?) -> AVLayerVideoGravity {
    fit == "cover" ? .resizeAspectFill : fit == "fill" ? .resize : .resizeAspect
}

/// What a Video plays: each draw says what it should do now, and what the
/// player does goes back as events (after the draw, never during it).
final class VideoPlayback: NSObject {
    let player = AVPlayer()
    private var node: Node?
    private weak var screen: Screen?
    private var shaped: ((CGFloat) -> Void)?
    // What the last draw asked for: only a change is acted on, so a player's
    // own controls aren't undone by the next draw.
    private var src: String?
    private var sound: String?
    private var parts: Value?
    private var loads = 0
    private var asked: Double?
    private var askedPlaying = false
    // Whether it should be playing now, and the last time given to onTime.
    private var on = false
    private var told: Double = 0
    private var ended = false
    private var ready = false
    private var seeks = 0
    private var ticks: Any?
    private var watches: [NSKeyValueObservation] = []
    private var stateWatch: NSKeyValueObservation?
    private var notes: [NSObjectProtocol] = []

    override init() {
        super.init()
        player.actionAtItemEnd = .pause
        ticks = player.addPeriodicTimeObserver(forInterval: CMTime(value: 1, timescale: 10), queue: .main) { [weak self] t in
            guard let self, self.ready, self.seeks == 0, !self.ended, self.player.timeControlStatus == .playing else { return }
            self.tell(t.seconds)
        }
        stateWatch = player.observe(\.timeControlStatus) { [weak self] _, _ in
            DispatchQueue.main.async { self?.changed() }
        }
    }

    func close() {
        loads += 1
        player.pause()
        unload()
        if let ticks { player.removeTimeObserver(ticks) }
        ticks = nil
        stateWatch = nil
        player.replaceCurrentItem(with: nil)
        node = nil
    }

    func draw(_ n: Node, _ s: Screen, _ shaped: @escaping (CGFloat) -> Void) {
        node = n
        screen = s
        self.shaped = shaped
        let want = n.number("time").map { Double($0) }
        let play = n.bool("playing") == true
        player.volume = Float(min(1, max(0, n.number("volume") ?? 1)))
        player.isMuted = n.bool("muted") == true
        let rate = Float(min(4, max(0.25, n.number("rate") ?? 1)))
        if player.defaultRate != rate {
            player.defaultRate = rate
            if on && player.rate != 0 { player.rate = rate }
        }
        let source = n.text("src") ?? n.values.first ?? ""
        // sound="": the video's own, as with none.
        let voice = n.text("sound").flatMap { $0.isEmpty ? nil : $0 }
        if source != src || voice != sound || n.args["parts"] != parts {
            src = source
            sound = voice
            parts = n.args["parts"]
            asked = want
            askedPlaying = play
            on = play
            load(source, at: want ?? 0)
            return
        }
        if want != asked {
            asked = want
            if let want, abs(want - told) > 0.0005 { seek(want) }
        }
        if play != askedPlaying {
            askedPlaying = play
            if play != on {
                on = play
                if play { start() } else { player.pause(); if ready && seeks == 0 { later { $0.tell($0.now) } } }
            }
        }
    }

    private var now: Double {
        let t = player.currentTime().seconds
        return t.isFinite ? t : 0
    }

    private func later(_ f: @escaping (VideoPlayback) -> Void) {
        DispatchQueue.main.async { [weak self] in if let self { f(self) } }
    }

    private func send(_ event: String, _ json: String = "null") {
        guard let node, let screen else { return }
        // (Every caller is on the main thread already.)
        MainActor.assumeIsolated { screen.send(node, event, json) }
    }

    private func tell(_ t: Double) {
        guard t.isFinite else { return }
        let ms = (max(0, t) * 1000).rounded() / 1000
        told = ms
        send("onTime", String(ms))
    }

    private func start() {
        guard ready else { return }
        if ended { seek(0) }
        player.play()
    }

    /// Exactly there (not the nearest key frame).
    private func seek(_ t: Double) {
        guard ready, let item = player.currentItem else { return }
        ended = false
        let length = item.duration.seconds
        let to = max(0, length.isFinite ? min(t, length) : t)
        told = t
        seeks += 1
        let mine = seeks
        player.seek(to: CMTime(seconds: to, preferredTimescale: 90000), toleranceBefore: .zero, toleranceAfter: .zero) { [weak self] _ in
            DispatchQueue.main.async {
                // (A newer one is on its way: that one tells.)
                guard let self, self.seeks == mine else { return }
                self.seeks = 0
                self.tell(to)
            }
        }
    }

    private func unload() {
        watches = []
        notes.forEach { NotificationCenter.default.removeObserver($0) }
        notes = []
        ready = false
        ended = false
        seeks = 0
    }

    private func fail(_ why: String) {
        ready = false
        on = false
        player.pause()
        if let json = (try? JSONEncoder().encode(why)).flatMap({ String(data: $0, encoding: .utf8) }) { send("onError", json) }
    }

    /// Where a `src` or a `sound` is: an address, or a file (nil when it's not there).
    private static func place(_ source: String) -> URL? {
        if source.hasPrefix("http://") || source.hasPrefix("https://"), let u = URL(string: source) {
            return u
        } else {
            let path = source.hasPrefix("file://") ? (URL(string: source)?.path ?? source) : (source as NSString).expandingTildeInPath
            let file = path.hasPrefix("/") ? URL(fileURLWithPath: path) : (Bundle.main.resourceURL ?? URL(fileURLWithPath: "/")).appendingPathComponent(path)
            return FileManager.default.fileExists(atPath: file.path) ? file : nil
        }
    }

    private func load(_ source: String, at t: Double) {
        player.pause()
        unload()
        loads += 1
        let mine = loads
        guard !source.isEmpty else { player.replaceCurrentItem(with: nil); return }
        let files = [source] + (sound.map { [$0] } ?? [])
        let urls = files.map(Self.place)
        if let gone = urls.firstIndex(where: { $0 == nil }) {
            player.replaceCurrentItem(with: nil)
            later { if $0.loads == mine { $0.fail("there's no file \(files[gone])") } }
            return
        }
        var pieces: [VideoPart]?
        if case .list(let rs)? = parts { pieces = rs.map(VideoPart.init) }
        guard pieces != nil || sound != nil else { return show(AVPlayerItem(url: urls[0]!), at: t) }
        // An edit: its pieces are put on a timeline of their own, which
        // plays through the cuts. (What's shown stays until it's ready.)
        let voice = sound == nil ? nil : urls[1]
        Task { @MainActor [weak self] in
            do {
                let edit = try await videoEdit(urls[0]!, voice, pieces)
                guard let self, self.loads == mine else { return }
                self.show(AVPlayerItem(asset: edit), at: t)
            } catch {
                guard let self, self.loads == mine else { return }
                self.fail((error as? VideoProblem)?.why ?? error.localizedDescription)
            }
        }
    }

    private func show(_ item: AVPlayerItem, at t: Double) {
        item.audioTimePitchAlgorithm = .timeDomain
        watches.append(item.observe(\.status, options: [.initial, .new]) { [weak self] item, _ in
            DispatchQueue.main.async { self?.settled(item, at: t) }
        })
        notes.append(NotificationCenter.default.addObserver(forName: AVPlayerItem.didPlayToEndTimeNotification, object: item, queue: .main) { [weak self] _ in
            guard let self, self.player.currentItem === item, !self.ended else { return }
            self.ended = true
            self.on = false
            self.tell(self.now)
            self.send("onEnd")
        })
        notes.append(NotificationCenter.default.addObserver(forName: AVPlayerItem.failedToPlayToEndTimeNotification, object: item, queue: .main) { [weak self] n in
            guard let self, self.player.currentItem === item else { return }
            self.fail((n.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? Error)?.localizedDescription ?? "the video stopped")
        })
        player.replaceCurrentItem(with: item)
    }

    private func settled(_ item: AVPlayerItem, at t: Double) {
        guard player.currentItem === item, !ready else { return }
        if item.status == .failed {
            let e = item.error as NSError?
            fail([e?.localizedDescription, e?.localizedFailureReason].compactMap { $0 }.joined(separator: " "))
        } else if item.status == .readyToPlay {
            ready = true
            let length = item.duration.seconds, size = item.presentationSize
            if size.width > 0 && size.height > 0 { shaped?(size.width / size.height) }
            // (The time asked for since it began to load, if any.)
            let from = asked ?? t
            send("onReady", "{\"duration\":\(length.isFinite ? length : 0),\"width\":\(Double(size.width)),\"height\":\(Double(size.height))}")
            if from > 0 { seek(from) } else { told = 0 }
            if on { player.play() }
        }
    }

    /// Played or paused by its own controls, a headset, or the system.
    private func changed() {
        guard ready, !ended else { return }
        let plays = player.timeControlStatus != .paused
        guard plays != on else { return }
        // (At its very end it stops by itself: onEnd says so.)
        if !plays, let d = player.currentItem?.duration.seconds, d.isFinite, now >= d - 0.05 { return }
        on = plays
        send("onPlaying", plays ? "true" : "false")
        if !plays && seeks == 0 { tell(now) }
    }
}

/// A Sheet's panel: `peek` tall at the bottom, opened (a tap on its handle,
/// or a drag) to `height`, or 85% of the room; its views scroll inside it.
struct SheetView<Content: View>: View {
    let node: Node
    let screen: Screen
    @ViewBuilder let content: () -> Content
    @State private var own = false
    @State private var dragged: CGFloat?

    private var open: Bool { node.bool("open") ?? own }
    private var peek: CGFloat { node.number("peek") ?? 96 }

    private func set(_ value: Bool) {
        own = value
        dragged = nil
        screen.send(node, "onChange", value ? "true" : "false")
    }

    /// handleSize="40 5": the handle's width and height.
    private var handleSize: (CGFloat, CGFloat) {
        let xs = (node.text("handleSize") ?? "").split(separator: " ").compactMap { Double($0) }
        return xs.count == 2 ? (CGFloat(xs[0]), CGFloat(xs[1])) : (36, 4)
    }

    var body: some View {
        GeometryReader { geo in
            let full: CGFloat = max(peek, node.number("height") ?? geo.size.height * 0.85)
            let h: CGFloat = min(full, max(peek, dragged ?? (open ? full : peek)))
            VStack(spacing: 0) {
                Spacer(minLength: 0)
                VStack(spacing: 0) {
                    Capsule().fill(color(node.text("handleColor")) ?? Color.primary.opacity(0.25)).frame(width: handleSize.0, height: handleSize.1)
                        .frame(maxWidth: .infinity).frame(height: 24)
                        .contentShape(Rectangle())
                        .onTapGesture { set(!open) }
                        // Measured on the screen: the handle moves with the finger.
                        .gesture(DragGesture(coordinateSpace: .global)
                            .onChanged { g in dragged = min(full, max(peek, (open ? full : peek) - g.translation.height)) }
                            .onEnded { g in
                                let speed: CGFloat = -(g.predictedEndTranslation.height - g.translation.height)
                                let at: CGFloat = dragged ?? h
                                set(abs(speed) > 120 ? speed > 0 : at > (peek + full) / 2)
                            })
                        .accessibilityElement()
                        .accessibilityLabel(node.text("description") ?? "Sheet")
                        .accessibilityAddTraits(.isButton)
                        .accessibilityValue(open ? "expanded" : "collapsed")
                        .accessibilityAction { set(!open) }
                    ScrollView { content() }
                }
                .frame(height: h)
                .frame(maxWidth: .infinity)
                .background(roundedShape(node.number("radius") == nil ? corners(node.text("radius")) ?? [16, 16, 0, 0] : [node.number("radius")!, node.number("radius")!, 0, 0]).fill(role("surface") ?? Color(white: 1)).shadow(color: .black.opacity(0.12), radius: 12, y: -4))
                .animation(dragged == nil ? .easeOut(duration: 0.25) : nil, value: h)
            }
        }
    }
}

/// One path of an Svg and how it's drawn (dash: on, off, ... as in SVG).
struct SvgLayer {
    let d: String
    let stroke: Color?
    let fill: Color?
    let lineWidth: CGFloat
    let dash: [CGFloat]
}

/// An Svg view: its paths drawn in the room its viewBox (or the paths' own
/// bounds) gives, scaled to fit its width and height, their lines scaled too.
struct SvgView: View {
    let layers: [SvgLayer]
    let viewBox: String?
    let width: CGFloat?
    let height: CGFloat?
    /// As wide as its parent, as tall as its viewBox's shape makes it.
    var stretch: Bool = false

    private var box: CGRect {
        let parts: [Double] = (viewBox ?? "").split(whereSeparator: { $0 == " " || $0 == "," }).compactMap { Double($0) }
        if parts.count == 4 {
            return CGRect(x: parts[0], y: parts[1], width: parts[2], height: parts[3])
        }
        var all = CGRect.null
        for l in layers {
            let margin: CGFloat = l.stroke == nil ? 0 : l.lineWidth / 2
            all = all.union(svgPath(l.d).boundingBoxOfPath.insetBy(dx: -margin, dy: -margin))
        }
        return all.isNull ? .zero : all
    }

    private var size: CGSize {
        let b = box
        let ratio: CGFloat = b.height > 0 ? b.width / b.height : 1
        let w: CGFloat = width ?? (height.map { $0 * ratio } ?? b.width)
        let h: CGFloat = height ?? (width.map { $0 / ratio } ?? b.height)
        return CGSize(width: w, height: h)
    }

    var body: some View {
        let b = box
        if stretch && b.width > 0 && b.height > 0 {
            GeometryReader { geo in
                let k = geo.size.width / b.width
                ZStack {
                    ForEach(layers.indices, id: \.self) { i in
                        SvgLayerView(layer: layers[i], box: b, scale: k)
                    }
                }
                .frame(width: geo.size.width, height: b.height * k)
            }
            .aspectRatio(b.width / b.height, contentMode: .fit)
            .frame(maxWidth: .infinity)
        } else {
            let s = size
            let k: CGFloat = b.width > 0 && b.height > 0 ? min(s.width / b.width, s.height / b.height) : 1
            ZStack {
                ForEach(layers.indices, id: \.self) { i in
                    SvgLayerView(layer: layers[i], box: b, scale: k)
                }
            }
            .frame(width: s.width, height: s.height)
        }
    }
}

/// One layer: filled, then its line (dashed if it has a dash pattern).
struct SvgLayerView: View {
    let layer: SvgLayer
    let box: CGRect
    let scale: CGFloat

    var body: some View {
        let shape = SvgShape(drawn: Path(svgPath(layer.d)), box: box)
        let dash: [CGFloat] = layer.dash.map { $0 * scale }
        let style = StrokeStyle(lineWidth: layer.lineWidth * scale, lineCap: .round, lineJoin: .round, dash: dash)
        ZStack {
            if let f = layer.fill { shape.fill(f) }
            if let l = layer.stroke { shape.stroke(l, style: style) }
        }
    }
}

/// A path in its box, scaled to fit the room it's given, in the middle.
struct SvgShape: Shape {
    let drawn: Path
    let box: CGRect

    func path(in rect: CGRect) -> Path {
        guard box.width > 0, box.height > 0 else { return Path() }
        let k: CGFloat = min(rect.width / box.width, rect.height / box.height)
        let dx: CGFloat = rect.minX + (rect.width - box.width * k) / 2 - box.minX * k
        let dy: CGFloat = rect.minY + (rect.height - box.height * k) / 2 - box.minY * k
        return drawn.applying(CGAffineTransform(translationX: dx, y: dy).scaledBy(x: k, y: k))
    }
}

/// SVG path data ("M24 96 L120 20 Z": every command, absolute and relative,
/// arcs too) as a path. What it can't read ends the path there.
func svgPath(_ d: String) -> CGPath {
    let path = CGMutablePath()
    let pattern = try! NSRegularExpression(pattern: "[MmLlHhVvCcSsQqTtAaZz]|[-+]?(?:\\d+\\.?\\d*|\\.\\d+)(?:[eE][-+]?\\d+)?")
    let text = d as NSString
    let tokens: [String] = pattern.matches(in: d, range: NSRange(location: 0, length: text.length)).map { text.substring(with: $0.range) }
    func isCmd(_ t: String) -> Bool { t.count == 1 && t.first!.isLetter }
    var i = 0
    var cmd = "M"
    var last = ""
    var x: CGFloat = 0, y: CGFloat = 0, startX: CGFloat = 0, startY: CGFloat = 0, ctrlX: CGFloat = 0, ctrlY: CGFloat = 0
    func n() -> CGFloat? {
        guard i < tokens.count, let v = Double(tokens[i]) else { return nil }
        i += 1
        return CGFloat(v)
    }
    while i < tokens.count {
        if isCmd(tokens[i]) { cmd = tokens[i]; i += 1 }
        let rel = cmd == cmd.lowercased()
        let c = cmd.uppercased()
        let ox: CGFloat = rel ? x : 0
        let oy: CGFloat = rel ? y : 0
        switch c {
        case "M":
            guard let a = n(), let b = n() else { return path }
            x = ox + a; y = oy + b
            path.move(to: CGPoint(x: x, y: y))
            startX = x; startY = y
            // More pairs after a move are lines.
            cmd = rel ? "l" : "L"
        case "L":
            guard let a = n(), let b = n() else { return path }
            x = ox + a; y = oy + b
            path.addLine(to: CGPoint(x: x, y: y))
        case "H":
            guard let a = n() else { return path }
            x = ox + a
            path.addLine(to: CGPoint(x: x, y: y))
        case "V":
            guard let b = n() else { return path }
            y = oy + b
            path.addLine(to: CGPoint(x: x, y: y))
        case "C", "S":
            let smooth = last == "C" || last == "S"
            var x1: CGFloat = smooth ? 2 * x - ctrlX : x
            var y1: CGFloat = smooth ? 2 * y - ctrlY : y
            if c == "C" {
                guard let a = n(), let b = n() else { return path }
                x1 = ox + a; y1 = oy + b
            }
            guard let a2 = n(), let b2 = n(), let a = n(), let b = n() else { return path }
            let x2: CGFloat = ox + a2, y2: CGFloat = oy + b2
            x = ox + a; y = oy + b
            path.addCurve(to: CGPoint(x: x, y: y), control1: CGPoint(x: x1, y: y1), control2: CGPoint(x: x2, y: y2))
            ctrlX = x2; ctrlY = y2
        case "Q", "T":
            let smooth = last == "Q" || last == "T"
            var qx: CGFloat = smooth ? 2 * x - ctrlX : x
            var qy: CGFloat = smooth ? 2 * y - ctrlY : y
            if c == "Q" {
                guard let a = n(), let b = n() else { return path }
                qx = ox + a; qy = oy + b
            }
            guard let a = n(), let b = n() else { return path }
            x = ox + a; y = oy + b
            path.addQuadCurve(to: CGPoint(x: x, y: y), control: CGPoint(x: qx, y: qy))
            ctrlX = qx; ctrlY = qy
        case "A":
            guard let rx = n(), let ry = n(), let turn = n(), let large = n(), let sweep = n(), let a = n(), let b = n() else { return path }
            let from = CGPoint(x: x, y: y)
            x = ox + a; y = oy + b
            addSvgArc(path, from: from, to: CGPoint(x: x, y: y), rx: rx, ry: ry, degrees: turn, large: large != 0, sweep: sweep != 0)
        case "Z":
            path.closeSubpath()
            x = startX; y = startY
            if i < tokens.count && !isCmd(tokens[i]) { i += 1 }
        default:
            i += 1
        }
        last = c
    }
    return path
}

/// An SVG arc (its two ends, radii, turn and flags) as cubic curves, as the
/// SVG specification works out its centre.
func addSvgArc(_ path: CGMutablePath, from p0: CGPoint, to p1: CGPoint, rx rx0: CGFloat, ry ry0: CGFloat, degrees: CGFloat, large: Bool, sweep: Bool) {
    var rx: CGFloat = abs(rx0)
    var ry: CGFloat = abs(ry0)
    if rx == 0 || ry == 0 || p0 == p1 {
        path.addLine(to: p1)
        return
    }
    let phi: CGFloat = degrees * .pi / 180
    let cosP: CGFloat = cos(phi)
    let sinP: CGFloat = sin(phi)
    let dx: CGFloat = (p0.x - p1.x) / 2
    let dy: CGFloat = (p0.y - p1.y) / 2
    let x1: CGFloat = cosP * dx + sinP * dy
    let y1: CGFloat = cosP * dy - sinP * dx
    let lambda: CGFloat = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry)
    if lambda > 1 {
        rx *= sqrt(lambda)
        ry *= sqrt(lambda)
    }
    let rxx: CGFloat = rx * rx
    let ryy: CGFloat = ry * ry
    let top: CGFloat = rxx * ryy - rxx * y1 * y1 - ryy * x1 * x1
    let bottom: CGFloat = rxx * y1 * y1 + ryy * x1 * x1
    var coef: CGFloat = bottom > 0 ? sqrt(max(0, top / bottom)) : 0
    if large == sweep { coef = -coef }
    let cxp: CGFloat = coef * rx * y1 / ry
    let cyp: CGFloat = -coef * ry * x1 / rx
    let cx: CGFloat = cosP * cxp - sinP * cyp + (p0.x + p1.x) / 2
    let cy: CGFloat = sinP * cxp + cosP * cyp + (p0.y + p1.y) / 2
    func angle(_ ux: CGFloat, _ uy: CGFloat, _ vx: CGFloat, _ vy: CGFloat) -> CGFloat {
        atan2(ux * vy - uy * vx, ux * vx + uy * vy)
    }
    let ux: CGFloat = (x1 - cxp) / rx
    let uy: CGFloat = (y1 - cyp) / ry
    let vx: CGFloat = (-x1 - cxp) / rx
    let vy: CGFloat = (-y1 - cyp) / ry
    let start: CGFloat = angle(1, 0, ux, uy)
    var turnBy: CGFloat = angle(ux, uy, vx, vy)
    if !sweep && turnBy > 0 { turnBy -= 2 * .pi }
    if sweep && turnBy < 0 { turnBy += 2 * .pi }
    let count: Int = max(1, Int(ceil(abs(turnBy) / (.pi / 2))))
    let step: CGFloat = turnBy / CGFloat(count)
    let k: CGFloat = 4 / 3 * tan(step / 4)
    func point(_ ex: CGFloat, _ ey: CGFloat) -> CGPoint {
        let px: CGFloat = cx + cosP * rx * ex - sinP * ry * ey
        let py: CGFloat = cy + sinP * rx * ex + cosP * ry * ey
        return CGPoint(x: px, y: py)
    }
    var t: CGFloat = start
    for _ in 0..<count {
        let c1: CGFloat = cos(t), s1: CGFloat = sin(t)
        let c2: CGFloat = cos(t + step), s2: CGFloat = sin(t + step)
        path.addCurve(to: point(c2, s2), control1: point(c1 - k * s1, s1 + k * c1), control2: point(c2 + k * s2, s2 - k * c2))
        t += step
    }
}

/// transition="fade" | "slide" | "scale": how a view comes in when it appears.
struct Appear: ViewModifier {
    let how: String
    @State private var shown = false
    @Environment(\.accessibilityReduceMotion) private var still

    func body(content: Content) -> some View {
        if how != "fade" && how != "slide" && how != "scale" || still {
            content
        } else {
            content
                .opacity(shown ? 1 : 0)
                .offset(y: how == "slide" && !shown ? 16 : 0)
                .scaleEffect(how == "scale" && !shown ? 0.85 : 1)
                .onAppear {
                    withAnimation(how == "scale" ? .spring(response: 0.3, dampingFraction: 0.7) : .easeOut(duration: how == "slide" ? 0.3 : 0.25)) { shown = true }
                }
        }
    }
}

/// The pointer over a view (a mouse or trackpad on an iPad or a Mac). On
/// a Mac: a hand for links and dragging, an I-beam for text. On an iPad the
/// pointer is a dot that takes the view's shape when it's something to tap.
struct Pointer: ViewModifier {
    let name: String?

    func body(content: Content) -> some View {
        let kind = name?.split(separator: " ").first.map(String.init) ?? ""
        #if os(macOS)
        if #available(macOS 15.0, *), let style = style(kind) {
            content.pointerStyle(style)
        } else {
            content
        }
        #else
        if ["pointer", "grab", "grabbing"].contains(kind) {
            content.hoverEffect(.highlight)
        } else {
            content
        }
        #endif
    }

    #if os(macOS)
    @available(macOS 15.0, *)
    private func style(_ kind: String) -> PointerStyle? {
        switch kind {
        case "pointer": return .link
        case "grab": return .grabIdle
        case "grabbing": return .grabActive
        case "text": return .horizontalText
        case "crosshair": return .rectSelection
        default: return nil
        }
    }
    #endif
}

/// A text color only where the app gives one: buttons keep their own.
struct Tint: ViewModifier {
    let color: Color?

    func body(content: Content) -> some View {
        if let color { content.foregroundStyle(color) } else { content }
    }
}

/// The whole app: the root component, or what went wrong.
struct ScreenRoot: View {
    @StateObject private var screen = Screen()
    @Environment(\.accessibilityReduceMotion) private var still

    /// A theme with no `theme dark` looks the same whatever the system's
    /// setting: its controls are drawn light, or dark on a dark background.
    private var oneLook: ColorScheme? {
        guard let light = appTheme.light, appTheme.dark == nil else { return nil }
        guard let c = light["background"]?.text.flatMap(plainColor) else { return .light }
        let v = c.resolve(in: EnvironmentValues())
        return 0.2126 * v.red + 0.7152 * v.green + 0.0722 * v.blue < 0.4 ? .dark : .light
    }

    var body: some View {
        VStack {
            if let tree = screen.tree {
                NodeView(node: tree, screen: screen)
            }
            if let e = screen.error {
                Text(e).foregroundStyle(.red).padding()
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .background { if let c = role("background") { c.ignoresSafeArea() } }
        // The window resized, the phone turned or folded, the keyboard came
        // up: the components draw again.
        .background(GeometryReader { g in
            Color.clear
                .onAppear { screen.resize(g.size, g.safeAreaInsets) }
                .onChange(of: g.size) { _, s in screen.resize(s, g.safeAreaInsets) }
                .onChange(of: g.safeAreaInsets) { _, e in screen.resize(g.size, e) }
                .modifier(Hinge(screen: screen, geometry: g))
        })
        .modifier(Keyboard(screen: screen))
        .onChange(of: still, initial: true) { _, on in screen.calm(on) }
        .preferredColorScheme(oneLook)
        .safeAreaInset(edge: .bottom) {
            if let h = screen.history, h.of > 0 {
                TimeBar(history: h, screen: screen)
            }
        }
    }
}

/// A foldable's hinge (iOS 27.1, iPhone Duo): how far it's open, and where
/// the fold lies on the screen. Nothing on a phone that doesn't fold.
struct Hinge: ViewModifier {
    let screen: Screen
    let geometry: GeometryProxy

    func body(content: Content) -> some View {
        #if os(iOS)
        if #available(iOS 27.1, *) {
            content.onHingeChange { _, now in
                guard let h = now.hinge else {
                    screen.hinged(nil, 0, [])
                    return
                }
                let state = h.status == .closed ? "closed" : h.status == .partiallyOpen ? "half" : "flat"
                // In the window's points: the geometry starts inside the safe area.
                let at = geometry.safeAreaInsets
                let folds = geometry.reservedRegions(kind: .division).map { $0.frame.offsetBy(dx: at.leading, dy: at.top) }
                screen.hinged(state, h.angle.degrees, folds)
            }
        } else {
            content
        }
        #else
        content
        #endif
    }
}

/// The on-screen keyboard's height, as it comes up and goes, and the app
/// going to the background and back (iOS).
struct Keyboard: ViewModifier {
    let screen: Screen

    func body(content: Content) -> some View {
        #if os(iOS)
        content
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillChangeFrameNotification)) { n in
                guard let end = n.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
                screen.keyboardFrame(end.minY, screenHeight: UIScreen.main.bounds.height)
            }
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
                screen.keyboardFrame(UIScreen.main.bounds.height, screenHeight: UIScreen.main.bounds.height)
            }
            .onReceive(NotificationCenter.default.publisher(for: UIApplication.didEnterBackgroundNotification)) { _ in screen.background(true) }
            .onReceive(NotificationCenter.default.publisher(for: UIApplication.willEnterForegroundNotification)) { _ in screen.background(false) }
        #else
        content
        #endif
    }
}

/// The bar that steps back and forward through the changes: "2/5  App: Button onClick".
struct TimeBar: View {
    let history: History
    let screen: Screen

    var body: some View {
        HStack(spacing: 12) {
            Button { screen.travel("$back") } label: { Image(systemName: "chevron.backward") }
                .disabled(history.at == 0)
                .accessibilityLabel("Step back")
            Text("\(history.at)/\(history.of)  \(history.label)")
                .font(.footnote.monospaced())
                .lineLimit(1)
                .frame(maxWidth: .infinity, alignment: .leading)
            Button { screen.travel("$forward") } label: { Image(systemName: "chevron.forward") }
                .disabled(history.at >= history.of)
                .accessibilityLabel("Step forward")
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
        .background(.bar)
    }
}

@main
struct ElysiumApp: App {
    init() {
        // A run without a window, for a test: print the tree's texts, press
        // the first button, print them again.
        #if os(macOS)
        // ...or drawn to a picture, "out.png 600x400", with no window on screen;
        // "scroll 80" after it scrolls the first ScrollView that far down first.
        if let asked = ProcessInfo.processInfo.environment["ELYSIUM_SCREEN_CHECK"], asked.contains(".png ") {
            MainActor.assumeIsolated {
                let words = asked.components(separatedBy: ".png ")
                let steps = words[1].split(separator: " ").map(String.init)
                let size = steps[0].split(separator: "x").compactMap { Double($0) }
                _ = NSApplication.shared
                let box = NSRect(x: 0, y: 0, width: size[0], height: size[1])
                let window = NSWindow(contentRect: box, styleMask: [.borderless], backing: .buffered, defer: false)
                let view = NSHostingView(rootView: ScreenRoot().environment(\.controlActiveState, .key))
                view.sizingOptions = []
                window.contentView = view
                view.frame = box
                func settle() {
                    RunLoop.main.run(until: Date().addingTimeInterval(0.6))
                    view.layoutSubtreeIfNeeded()
                }
                func scroller(_ v: NSView) -> NSScrollView? {
                    if let s = v as? NSScrollView { return s }
                    return v.subviews.lazy.compactMap(scroller).first
                }
                settle()
                for (what, how) in zip(steps.dropFirst(), steps.dropFirst(2)) {
                    let at = how.split(separator: ",").compactMap { Double($0) }
                    if what == "scroll", at.count == 1, let s = scroller(view) {
                        s.contentView.scroll(to: NSPoint(x: 0, y: at[0]))
                        s.reflectScrolledClipView(s.contentView)
                        settle()
                    }
                }
                if let rep = view.bitmapImageRepForCachingDisplay(in: box) {
                    view.cacheDisplay(in: box, to: rep)
                    try? rep.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: words[0] + ".png"))
                }
            }
            exit(0)
        }
        #endif
        if ProcessInfo.processInfo.environment["ELYSIUM_SCREEN_CHECK"] != nil {
            MainActor.assumeIsolated {
                let screen = Screen()
                func texts(_ n: Node?) -> [String] {
                    guard let n else { return [] }
                    let own = n.type == "Text" ? [n.shown] : (n.type == "Button" ? ["[" + (n.text("label") ?? "") + "]"] : [])
                    return own + n.children.flatMap(texts)
                }
                func first(_ n: Node?, _ type: String) -> Node? {
                    guard let n else { return nil }
                    if n.type == type { return n }
                    return n.children.lazy.compactMap { first($0, type) }.first
                }
                print(texts(screen.tree).joined(separator: " | "))
                if let b = first(screen.tree, "Button") { screen.send(b, "onClick") }
                print(texts(screen.tree).joined(separator: " | "))
                if let e = screen.error { print("error: " + e) }
            }
            exit(0)
        }
    }

    var body: some Scene {
        #if os(macOS)
        // `ui.desktop.window` in damn.json: the size it opens at, and its least.
        let asked = (Bundle.main.object(forInfoDictionaryKey: "DamnWindow") as? [String: Double] ?? [:]).mapValues { CGFloat($0) }
        WindowGroup {
            ScreenRoot()
                .frame(minWidth: asked["minWidth"], maxWidth: .infinity, minHeight: asked["minHeight"], maxHeight: .infinity)
        }
        .defaultSize(width: asked["width"] ?? max(960, asked["minWidth"] ?? 0), height: asked["height"] ?? max(640, asked["minHeight"] ?? 0))
        #else
        WindowGroup {
            ScreenRoot()
        }
        #endif
    }
}

/// A child's share of the room its Row or Column leaves (`grow`), and its
/// smallest and largest size (`minWidth`, `maxWidth`, ...).
struct GrowKey: LayoutValueKey { static let defaultValue: CGFloat = 0 }
struct LeastKey: LayoutValueKey { static let defaultValue: [CGFloat] = [0, 0] }

/// The edges a child of a Stack is pinned to: top, left, right, bottom.
struct PinKey: LayoutValueKey { static let defaultValue: [CGFloat?] = [nil, nil, nil, nil] }

/// Row and Column laid out as on the web (flexbox): children `spacing`
/// apart along it, `justify` placing them along it ("start", "center",
/// "end", "between", "around", "evenly"), `align` across it ("start",
/// "center", "end", "stretch"), children with `grow` sharing the room left
/// over, and a Row with `wrap` breaking into lines.
struct Flex: Layout {
    var row: Bool
    var spacing: CGFloat
    var align: String
    var justify: String
    var wrap: Bool
    /// Take all the room along it that's offered (a Row; a Column with a
    /// height of its own), instead of only what its children need.
    var fill: Bool
    /// A Row's height or minHeight, inside its padding: its children stretch to it.
    var tall: CGFloat = 0

    private func main(_ s: CGSize) -> CGFloat { row ? s.width : s.height }
    private func cross(_ s: CGSize) -> CGFloat { row ? s.height : s.width }
    private func least(_ v: LayoutSubview) -> CGFloat { v[LeastKey.self][row ? 0 : 1] }
    private func size(main m: CGFloat?, cross c: CGFloat?) -> ProposedViewSize {
        row ? ProposedViewSize(width: m, height: c) : ProposedViewSize(width: c, height: m)
    }

    /// A child's size. One in a Row taller than the Row may be is asked again
    /// within that height: a ScrollView then scrolls instead of running off.
    private func measure(_ v: LayoutSubview, _ m: CGFloat?, _ c: CGFloat?, _ proposal: ProposedViewSize) -> CGSize {
        let s = v.sizeThatFits(size(main: m, cross: c))
        if row, let h = proposal.height, h.isFinite, s.height > h { return v.sizeThatFits(ProposedViewSize(width: m, height: h)) }
        return s
    }

    /// Each line of children: their indices and sizes along and across.
    private func lines(_ proposal: ProposedViewSize, _ subviews: Subviews) -> (lines: [[(Int, CGFloat, CGFloat)]], room: CGFloat?) {
        let room = row ? proposal.width : proposal.height
        // A Row measures its children at their own height, as tall as the tallest
        // (they stretch to it after); a Column offers its width, for text to wrap.
        let across = row ? nil : proposal.width
        let finite = room.flatMap { $0.isFinite ? $0 : nil }
        var out: [[(Int, CGFloat, CGFloat)]] = [[]]
        var used: CGFloat = 0
        for (i, v) in subviews.enumerated() {
            let s = measure(v, nil, across, proposal)
            let m = main(s)
            if wrap, let r = finite, !out[out.count - 1].isEmpty, used + spacing + m > r {
                out.append([])
                used = 0
            }
            used += (out[out.count - 1].isEmpty ? 0 : spacing) + m
            out[out.count - 1].append((i, m, cross(s)))
        }
        // Growing children share the room the others leave, whatever they hold
        // (as on the web: text in them wraps, a ScrollView scrolls), and none
        // gets less than its minWidth (minHeight in a Column).
        if let r = finite {
            for l in out.indices {
                var growing: [Int] = []
                var taken: CGFloat = spacing * CGFloat(max(0, out[l].count - 1))
                for k in out[l].indices {
                    if subviews[out[l][k].0][GrowKey.self] > 0 { growing.append(k) } else { taken += out[l][k].1 }
                }
                while !growing.isEmpty {
                    var total: CGFloat = 0
                    for k in growing { total += subviews[out[l][k].0][GrowKey.self] }
                    let free: CGFloat = max(0, r - taken)
                    var small: [Int] = []
                    for k in growing {
                        let v = subviews[out[l][k].0]
                        if least(v) > free * v[GrowKey.self] / total { small.append(k) }
                    }
                    let settled = small.isEmpty ? growing : small
                    for k in settled {
                        let v = subviews[out[l][k].0]
                        let mm: CGFloat = small.isEmpty ? free * v[GrowKey.self] / total : least(v)
                        let s = measure(v, mm, across, proposal)
                        out[l][k] = (out[l][k].0, mm, cross(s))
                        taken += mm
                    }
                    growing.removeAll { settled.contains($0) }
                }
            }
        }
        return (out, finite)
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let (ls, room) = lines(proposal, subviews)
        // Plain loops: the same sums as map/reduce chains, which Swift's type
        // checker can take too long over on a slower machine.
        var widest: CGFloat = 0
        var c: CGFloat = 0
        for l in ls {
            var along: CGFloat = 0
            var thick: CGFloat = 0
            for item in l {
                along += item.1
                thick = max(thick, item.2)
            }
            along += spacing * CGFloat(max(0, l.count - 1))
            widest = max(widest, along)
            c += thick
        }
        c += spacing * CGFloat(max(0, ls.count - 1))
        c = max(c, tall)
        let grows = subviews.contains { $0[GrowKey.self] > 0 }
        let m: CGFloat = (fill || grows || justify != "start") ? (room ?? widest) : widest
        // A Column that places its children across takes the width it's offered.
        if !row, align != "start", let across = proposal.width, across.isFinite {
            c = max(c, across)
        }
        return row ? CGSize(width: m, height: c) : CGSize(width: c, height: m)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let (ls, _) = lines(ProposedViewSize(width: bounds.width, height: bounds.height), subviews)
        let room = main(bounds.size)
        var at = row ? bounds.minY : bounds.minX
        let lineCross: (Int) -> CGFloat = { l in ls.count == 1 ? cross(bounds.size) : (ls[l].map { $0.2 }.max() ?? 0) }
        for (l, line) in ls.enumerated() {
            let lc = lineCross(l)
            let sizes: CGFloat = line.reduce(CGFloat(0)) { $0 + $1.1 }
            let used: CGFloat = sizes + spacing * CGFloat(max(0, line.count - 1))
            let free = max(0, room - used)
            let n = CGFloat(line.count)
            var start: CGFloat = 0, gap = spacing
            switch justify {
            case "center": start = free / 2
            case "end": start = free
            case "between": gap = spacing + (n > 1 ? free / (n - 1) : 0)
            case "around": gap = spacing + free / n; start = free / n / 2
            case "evenly": gap = spacing + free / (n + 1); start = free / (n + 1)
            default: break
            }
            var pos = (row ? bounds.minX : bounds.minY) + start
            for (i, m, c) in line {
                let cc = align == "stretch" ? lc : c
                let off: CGFloat = align == "center" ? (lc - cc) / 2 : align == "end" ? lc - cc : 0
                let p = row ? CGPoint(x: pos, y: at + off) : CGPoint(x: at + off, y: pos)
                subviews[i].place(at: p, anchor: .topLeading, proposal: size(main: m, cross: cc))
                pos += m + gap
            }
            at += lc + spacing
        }
    }
}

/// A Stack: its children on top of each other at its top left corner, as
/// big as the biggest; a child with `top`, `left`, `right` or `bottom` is
/// pinned that far from those edges instead (both left and right: it
/// stretches between them), and doesn't make the Stack bigger.
struct Pinned: Layout {
    /// Take the width offered (its parent stretches it), not only its children's.
    var fill = false

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        var w: CGFloat = 0, h: CGFloat = 0
        for v in subviews where v[PinKey.self].allSatisfy({ $0 == nil }) {
            let s = v.sizeThatFits(proposal)
            w = max(w, s.width)
            h = max(h, s.height)
        }
        if fill, let offered = proposal.width, offered.isFinite { w = max(w, offered) }
        return CGSize(width: w, height: h)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        for v in subviews {
            let pin = v[PinKey.self]
            let (top, left, right, bottom) = (pin[0], pin[1], pin[2], pin[3])
            let w: CGFloat? = left != nil && right != nil ? bounds.width - left! - right! : nil
            let h: CGFloat? = top != nil && bottom != nil ? bounds.height - top! - bottom! : nil
            let s = v.sizeThatFits(ProposedViewSize(width: w ?? (pin.allSatisfy { $0 == nil } ? bounds.width : nil), height: h ?? (pin.allSatisfy { $0 == nil } ? bounds.height : nil)))
            let x = left.map { bounds.minX + $0 } ?? right.map { bounds.maxX - $0 - s.width } ?? bounds.minX
            let y = top.map { bounds.minY + $0 } ?? bottom.map { bounds.maxY - $0 - s.height } ?? bounds.minY
            v.place(at: CGPoint(x: x, y: y), anchor: .topLeading, proposal: ProposedViewSize(width: w ?? s.width, height: h ?? s.height))
        }
    }
}

/// A Button's variant the theme doesn't name still has its colour.
func variantColour(_ v: String) -> Color? {
    switch v {
    case "danger": return Color(red: 0.706, green: 0.137, blue: 0.094)
    case "success": return Color(red: 0.082, green: 0.502, blue: 0.239)
    case "warning": return Color(red: 0.706, green: 0.325, blue: 0.035)
    default: return nil
    }
}
