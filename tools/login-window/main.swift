// inbox-login-window: the one window a person needs to connect an account.
//
//   inbox-login-window cookies   < LoginCookiesParams JSON   -> field map JSON on stdout
//   inbox-login-window qr TITLE  < one QR payload per line   (window closes on EOF)
//
// `cookies` runs a mautrix bridgev2 "cookies" login step: it opens the
// network's own login page in a private web view (nothing is stored on disk),
// waits until the person is logged in, and collects the cookies and request
// headers the bridge asked for. `inbox login` hands them to the bridge on
// 127.0.0.1. Nothing goes anywhere else.
//
// Exit status: 0 done, 1 window closed, 2 bad input.

import AppKit
import CoreImage
import WebKit

func fail(_ msg: String, _ code: Int32 = 2) -> Never {
    FileHandle.standardError.write((msg + "\n").data(using: .utf8)!)
    exit(code)
}

/// Tests set INBOX_LOGIN_HIDDEN=1: the window stays off-screen and never
/// takes the front from the person at the Mac.
let hidden = ProcessInfo.processInfo.environment["INBOX_LOGIN_HIDDEN"] == "1"

func makeWindow(title: String, size: NSSize) -> NSWindow {
    let w = NSWindow(contentRect: NSRect(origin: .zero, size: size),
                     styleMask: [.titled, .closable, .resizable], backing: .buffered, defer: false)
    w.title = title
    w.center()
    if hidden { w.setFrameOrigin(NSPoint(x: -20000, y: -20000)) }
    return w
}

func bringForward(_ w: NSWindow) {
    if hidden { w.orderBack(nil); return }
    w.makeKeyAndOrderFront(nil)
    NSApp.activate(ignoringOtherApps: true)
}

/// Progress for the login log. Names and page paths only, never values.
func note(_ msg: String) {
    FileHandle.standardError.write(("login window: " + msg + "\n").data(using: .utf8)!)
}

/// Without a menu bar ⌘V, ⌘C and ⌘A do nothing, and nobody types a password
/// from a password manager by hand.
func installMenu() {
    let bar = NSMenu()
    func add(_ title: String, _ items: [(String, Selector, String)]) {
        let item = NSMenuItem()
        let menu = NSMenu(title: title)
        for (name, action, key) in items { menu.addItem(withTitle: name, action: action, keyEquivalent: key) }
        item.submenu = menu
        bar.addItem(item)
    }
    add("local-inbox", [("Quit", #selector(NSApplication.terminate(_:)), "q")])
    add("Edit", [
        ("Undo", Selector(("undo:")), "z"), ("Redo", Selector(("redo:")), "Z"),
        ("Cut", #selector(NSText.cut(_:)), "x"), ("Copy", #selector(NSText.copy(_:)), "c"),
        ("Paste", #selector(NSText.paste(_:)), "v"), ("Select All", #selector(NSText.selectAll(_:)), "a"),
    ])
    add("Window", [("Close", #selector(NSWindow.performClose(_:)), "w")])
    NSApp.mainMenu = bar
}

final class Closer: NSObject, NSWindowDelegate {
    func windowWillClose(_ n: Notification) { exit(1) }
}

// MARK: cookies

/// Captures headers that page scripts set on fetch/XHR requests.
let hookJS = """
(() => {
  const post = (url, name, value) => {
    try { window.webkit.messageHandlers.capture.postMessage({url: String(new URL(url, location.href)), name: String(name), value: String(value)}); } catch (e) {}
  };
  const open = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (m, url) { this.__url = url; return open.apply(this, arguments); };
  const set = XMLHttpRequest.prototype.setRequestHeader;
  XMLHttpRequest.prototype.setRequestHeader = function (n, v) { post(this.__url || location.href, n, v); return set.apply(this, arguments); };
  const f = window.fetch;
  window.fetch = function (input, init) {
    try {
      const url = typeof input === 'string' ? input : (input && input.url) || location.href;
      const h = new Headers((init && init.headers) || (input && input.headers) || {});
      h.forEach((v, n) => post(url, n, v));
    } catch (e) {}
    return f.apply(this, arguments);
  };
})();
"""

struct Field {
    let id: String
    let required: Bool
    let pattern: NSRegularExpression?
    let sources: [[String: Any]]
}

/// A page's popup, for example "Continue with Google".
final class Popup: NSObject, NSWindowDelegate {
    let window: NSWindow
    let web: WKWebView
    init(_ web: WKWebView) {
        self.web = web
        window = makeWindow(title: "local-inbox: log in", size: NSSize(width: 480, height: 640))
        window.isReleasedWhenClosed = false
        window.contentView = web
        super.init()
        bringForward(window)
    }
}

final class CookieLogin: NSObject, WKScriptMessageHandler, WKNavigationDelegate, WKUIDelegate {
    let params: [String: Any]
    let fields: [Field]
    let waitFor: NSRegularExpression?
    var headers: [(url: String, name: String, value: String)] = []
    var special: [String: String] = [:]
    let web: WKWebView
    let window: NSWindow
    var timer: Timer?
    let closer = Closer()
    let status = NSTextField(labelWithString: "Log in here. This window closes by itself once you're connected.")
    var popups: [Popup] = []
    /// When the page that means "logged in" first showed.
    var reachedAt: Date?
    var triedFallback = false
    var lastMissing = ""

    init(params: [String: Any]) {
        self.params = params
        fields = (params["fields"] as? [[String: Any]] ?? []).map { f in
            Field(id: f["id"] as? String ?? "",
                  required: f["required"] as? Bool ?? false,
                  pattern: (f["pattern"] as? String).flatMap { try? NSRegularExpression(pattern: $0) },
                  sources: f["sources"] as? [[String: Any]] ?? [])
        }
        waitFor = (params["wait_for_url_pattern"] as? String).flatMap { try? NSRegularExpression(pattern: $0) }
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        web = WKWebView(frame: .zero, configuration: config)
        // A current Safari: some sites serve less to unknown browsers.
        web.customUserAgent = (params["user_agent"] as? String)
            ?? "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Safari/605.1.15"
        window = makeWindow(title: "local-inbox: log in", size: NSSize(width: 520, height: 760))
        super.init()
        config.userContentController.add(self, name: "capture")
        config.userContentController.addUserScript(
            WKUserScript(source: hookJS, injectionTime: .atDocumentStart, forMainFrameOnly: false))
        web.navigationDelegate = self
        web.uiDelegate = self
        config.preferences.javaScriptCanOpenWindowsAutomatically = true
        status.alignment = .center
        status.textColor = .secondaryLabelColor
        status.lineBreakMode = .byTruncatingTail
        let box = NSView()
        for v in [web, status] as [NSView] {
            v.translatesAutoresizingMaskIntoConstraints = false
            box.addSubview(v)
        }
        NSLayoutConstraint.activate([
            web.topAnchor.constraint(equalTo: box.topAnchor),
            web.leadingAnchor.constraint(equalTo: box.leadingAnchor),
            web.trailingAnchor.constraint(equalTo: box.trailingAnchor),
            status.topAnchor.constraint(equalTo: web.bottomAnchor, constant: 8),
            status.bottomAnchor.constraint(equalTo: box.bottomAnchor, constant: -8),
            status.leadingAnchor.constraint(equalTo: box.leadingAnchor, constant: 12),
            status.trailingAnchor.constraint(equalTo: box.trailingAnchor, constant: -12),
        ])
        window.contentView = box
        window.setContentSize(NSSize(width: 520, height: 780))
        if let hint = params["hint"] as? String { status.stringValue = hint }
        window.delegate = closer
    }

    func start() {
        let store = web.configuration.websiteDataStore.httpCookieStore
        let initial = params["initial_cookies"] as? [[String: Any]] ?? []
        let group = DispatchGroup()
        for c in initial {
            var props: [HTTPCookiePropertyKey: Any] = [
                .name: c["name"] as? String ?? "", .value: c["value"] as? String ?? "",
                .domain: c["domain"] as? String ?? "", .path: c["path"] as? String ?? "/",
            ]
            if c["secure"] as? Bool == true { props[.secure] = "TRUE" }
            if let cookie = HTTPCookie(properties: props) {
                group.enter()
                store.setCookie(cookie) { group.leave() }
            }
        }
        group.notify(queue: .main) {
            guard let s = self.params["url"] as? String, let url = URL(string: s) else { fail("no url") }
            self.web.load(URLRequest(url: url))
            bringForward(self.window)
            self.timer = Timer.scheduledTimer(withTimeInterval: 1.5, repeats: true) { _ in self.check() }
        }
    }

    func userContentController(_ c: WKUserContentController, didReceive m: WKScriptMessage) {
        guard let d = m.body as? [String: String], let u = d["url"], let n = d["name"], let v = d["value"] else { return }
        headers.append((u, n, v))
        if headers.count > 2000 { headers.removeFirst(500) }
    }

    func webView(_ w: WKWebView, createWebViewWith c: WKWebViewConfiguration, for a: WKNavigationAction,
                 windowFeatures f: WKWindowFeatures) -> WKWebView? {
        let child = WKWebView(frame: .zero, configuration: c)
        child.customUserAgent = web.customUserAgent
        child.uiDelegate = self
        popups.append(Popup(child))
        note("popup opened")
        return child
    }

    func webViewDidClose(_ w: WKWebView) {
        popups.filter { $0.web === w }.forEach { $0.window.close() }
        popups.removeAll { $0.web === w }
    }

    func webView(_ w: WKWebView, didFailProvisionalNavigation n: WKNavigation!, withError e: Error) {
        note("page did not load: \((e as NSError).domain) \((e as NSError).code)")
        if reachedAt == nil { status.stringValue = "The page didn't load. Check your connection, then close this window and try again." }
    }

    func matches(_ re: NSRegularExpression?, _ s: String) -> Bool {
        guard let re = re else { return true }
        return re.firstMatch(in: s, range: NSRange(s.startIndex..., in: s)) != nil
    }

    func check() {
        let current = web.url?.absoluteString ?? ""
        if reachedAt == nil {
            if waitFor != nil && !matches(waitFor, current) { return }
            reachedAt = Date()
            if waitFor != nil {
                note("logged in, collecting")
                status.stringValue = "Logged in. Connecting…"
            }
        }
        let js = params["extract_js"] as? String
        let finish: ([HTTPCookie]) -> Void = { cookies in
            var out: [String: String] = [:]
            for f in self.fields {
                for src in f.sources {
                    if let v = self.value(src, field: f.id, cookies: cookies), !v.isEmpty, self.matches(f.pattern, v) {
                        out[f.id] = v
                        break
                    }
                }
            }
            let missing = self.fields.filter { $0.required && out[$0.id] == nil }
            if !missing.isEmpty { self.stillMissing(missing.map { $0.id }); return }
            self.timer?.invalidate()
            let data = try! JSONSerialization.data(withJSONObject: out)
            FileHandle.standardOutput.write(data)
            FileHandle.standardOutput.write("\n".data(using: .utf8)!)
            exit(0)
        }
        let collect = {
            self.web.configuration.websiteDataStore.httpCookieStore.getAllCookies { finish($0) }
        }
        if let js = js, special.isEmpty {
            web.callAsyncJavaScript("return await (\(js));", arguments: [:], in: nil, in: .page) { r in
                if case .success(let v) = r, let d = v as? [String: Any] {
                    for (k, v) in d { self.special[k] = "\(v)" }
                }
                collect()
            }
        } else {
            collect()
        }
    }

    /// Logged in, but the page hasn't sent every header the bridge needs:
    /// go once to a page that does (`fallback_url`), and say so if even that
    /// doesn't help.
    func stillMissing(_ ids: [String]) {
        let list = ids.sorted().joined(separator: ", ")
        if list != lastMissing {
            lastMissing = list
            note("still missing: \(list)")
        }
        guard waitFor != nil, let since = reachedAt else { return }
        let waited = Date().timeIntervalSince(since)
        if !triedFallback, waited > 12, let s = params["fallback_url"] as? String, let u = URL(string: s) {
            triedFallback = true
            note("loading the second page")
            web.load(URLRequest(url: u))
        } else if waited > 60 {
            status.stringValue = "You're logged in, but the site didn't send what the bridge needs. Please close this window."
        }
    }

    func value(_ src: [String: Any], field: String, cookies: [HTTPCookie]) -> String? {
        let name = src["name"] as? String ?? ""
        switch src["type"] as? String {
        case "cookie":
            let dom = src["cookie_domain"] as? String
            return cookies.first { $0.name == name && (dom == nil || $0.domain.hasSuffix(dom!.trimmingCharacters(in: CharacterSet(charactersIn: ".")))) }?.value
        case "request_header":
            let re = (src["request_url_regex"] as? String).flatMap { try? NSRegularExpression(pattern: $0) }
            if name.lowercased() == "cookie" {
                // WebKit adds the Cookie header itself, out of the page's
                // reach: rebuild it from the cookie store for that host.
                let host = (src["request_url_regex"] as? String).flatMap { r -> String? in
                    let m = try? NSRegularExpression(pattern: "https?://([a-z0-9.-]+)", options: .caseInsensitive)
                    let s = r.replacingOccurrences(of: "\\.", with: ".")
                    guard let hit = m?.firstMatch(in: s, range: NSRange(s.startIndex..., in: s)),
                          let rg = Range(hit.range(at: 1), in: s) else { return nil }
                    return String(s[rg])
                } ?? (web.url?.host ?? "")
                let jar = cookies.filter { c in
                    let d = c.domain.hasPrefix(".") ? String(c.domain.dropFirst()) : c.domain
                    return host == d || host.hasSuffix("." + d)
                }
                return jar.isEmpty ? nil : jar.map { "\($0.name)=\($0.value)" }.joined(separator: "; ")
            }
            if name.lowercased() == "user-agent" { return web.customUserAgent }
            return headers.last { $0.name.lowercased() == name.lowercased() && matches(re, $0.url) }?.value
        case "local_storage":
            return nil
        case "special":
            // The page script answers by field id.
            return special[field] ?? special[name]
        default:
            return nil
        }
    }
}

// MARK: qr

final class QRWindow {
    let window: NSWindow
    let image = NSImageView()
    let closer = Closer()

    init(title: String) {
        window = makeWindow(title: "local-inbox", size: NSSize(width: 420, height: 500))
        let label = NSTextField(wrappingLabelWithString: title)
        label.alignment = .center
        label.font = .systemFont(ofSize: 14)
        image.imageScaling = .scaleProportionallyUpOrDown
        let stack = NSStackView(views: [label, image])
        stack.orientation = .vertical
        stack.edgeInsets = NSEdgeInsets(top: 20, left: 20, bottom: 20, right: 20)
        image.widthAnchor.constraint(equalToConstant: 360).isActive = true
        image.heightAnchor.constraint(equalToConstant: 360).isActive = true
        window.contentView = stack
        window.delegate = closer
    }

    func show(_ payload: String) {
        let f = CIFilter(name: "CIQRCodeGenerator")!
        f.setValue(payload.data(using: .utf8), forKey: "inputMessage")
        f.setValue("M", forKey: "inputCorrectionLevel")
        guard let code = f.outputImage?.transformed(by: CGAffineTransform(scaleX: 12, y: 12)) else { return }
        // A white margin (quiet zone): phones can't read the code without
        // one, least of all on a dark window.
        let m: CGFloat = 48
        let out = code.transformed(by: CGAffineTransform(translationX: m, y: m))
            .composited(over: CIImage(color: .white).cropped(to: CGRect(x: 0, y: 0, width: code.extent.width + 2 * m, height: code.extent.height + 2 * m)))
        let rep = NSCIImageRep(ciImage: out)
        let img = NSImage(size: rep.size)
        img.addRepresentation(rep)
        image.image = img
        if hidden {
            // Tests read back what would be shown.
            if let out = ProcessInfo.processInfo.environment["INBOX_LOGIN_QR_OUT"],
               let tiff = img.tiffRepresentation, let rep = NSBitmapImageRep(data: tiff),
               let png = rep.representation(using: .png, properties: [:]) {
                try? png.write(to: URL(fileURLWithPath: out))
            }
        }
        bringForward(window)
    }
}

// MARK: main

let app = NSApplication.shared
// A Dock icon, so the window can be found again after a look at the password
// manager or the phone.
app.setActivationPolicy(hidden ? .accessory : .regular)
installMenu()
let args = CommandLine.arguments
var keep: AnyObject?

switch args.count > 1 ? args[1] : "" {
case "cookies":
    let input = FileHandle.standardInput.readDataToEndOfFile()
    guard let params = (try? JSONSerialization.jsonObject(with: input)) as? [String: Any] else { fail("cookies: expected JSON on stdin") }
    let login = CookieLogin(params: params)
    keep = login
    DispatchQueue.main.async { login.start() }
case "qr":
    let q = QRWindow(title: args.count > 2 ? args[2] : "Scan this code")
    keep = q
    DispatchQueue.global().async {
        while let line = readLine() {
            let s = line.trimmingCharacters(in: .whitespacesAndNewlines)
            if s.isEmpty { continue }
            DispatchQueue.main.async { q.show(s) }
        }
        exit(0)
    }
default:
    fail("usage: inbox-login-window cookies < params.json | qr TITLE < codes")
}
app.run()
