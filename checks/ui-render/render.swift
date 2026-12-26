// Renders the built page in WebKit without showing a window. Saves a picture of each case and prints its problems.
// Usage: render <built page folder> <cases.json> <output folder>
import AppKit
import WebKit

struct Case: Decodable { let name: String; let query: String; let width: Double; let height: Double }
struct Plan: Decodable { let inspect: String; let cases: [Case] }

final class Files: NSObject, WKURLSchemeHandler {
    let root: URL
    init(_ root: URL) { self.root = root }
    func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
        let url = task.request.url!
        let file = root.appendingPathComponent(url.path.isEmpty || url.path == "/" ? "index.html" : url.path)
        guard let data = try? Data(contentsOf: file) else { task.didFailWithError(URLError(.fileDoesNotExist)); return }
        let types = ["html": "text/html", "js": "text/javascript", "css": "text/css", "svg": "image/svg+xml", "png": "image/png", "jpg": "image/jpeg", "woff2": "font/woff2"]
        let type = types[file.pathExtension] ?? "application/octet-stream"
        let headers = ["Content-Type": type, "Access-Control-Allow-Origin": "*"]
        task.didReceive(HTTPURLResponse(url: url, statusCode: 200, httpVersion: "HTTP/1.1", headerFields: headers)!)
        task.didReceive(data)
        task.didFinish()
    }
    func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}
}

let collectErrors = """
window.__errors = []
addEventListener('error', (e) => __errors.push(e.message || `did not load: ${e.target.src || e.target.href}`), true)
addEventListener('unhandledrejection', (e) => __errors.push(String(e.reason)))
for (const level of ['error', 'warn']) { const log = console[level]; console[level] = (...a) => { __errors.push(a.map(String).join(' ')); log(...a) } }
"""
/// The page is ready when it is drawn, its pictures and fonts are there, and it had time to measure itself.
let whenReady = """
for (let i = 0; i < 100 && !document.querySelector('.app') && !__errors.length; i++) await new Promise((go) => setTimeout(go, 20))
await document.fonts.ready
await Promise.all([...document.images].map((image) => image.decode().catch(() => {})))
await new Promise((go) => setTimeout(go, 120))
return JSON.stringify((0, eval)(inspect))
"""

@MainActor
func render(_ item: Case, inspect: String, from root: URL, to out: URL) async -> [String] {
    let conf = WKWebViewConfiguration()
    conf.setURLSchemeHandler(Files(root), forURLScheme: "app")
    conf.userContentController.addUserScript(WKUserScript(source: collectErrors, injectionTime: .atDocumentStart, forMainFrameOnly: true))
    let frame = NSRect(x: 0, y: 0, width: item.width, height: item.height)
    let web = WKWebView(frame: frame, configuration: conf)
    let window = NSWindow(contentRect: frame.offsetBy(dx: -20000, dy: -20000), styleMask: [.borderless], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.appearance = NSAppearance(named: .darkAqua)
    window.contentView = web
    defer { window.close() }
    web.load(URLRequest(url: URL(string: "app://localhost/?\(item.query)")!))
    while web.isLoading { try? await Task.sleep(for: .milliseconds(10)) }
    do {
        let answer = try await web.callAsyncJavaScript(whenReady, arguments: ["inspect": inspect], contentWorld: .page) as? String ?? "[]"
        let image = try await web.takeSnapshot(configuration: nil)
        guard let tiff = image.tiffRepresentation, let png = NSBitmapImageRep(data: tiff)?.representation(using: .png, properties: [:])
        else { return ["no picture could be taken"] }
        try png.write(to: out.appendingPathComponent("\(item.name).png"))
        return try JSONDecoder().decode([String].self, from: Data(answer.utf8))
    } catch {
        return ["the page did not render: \(error)"]
    }
}

let args = CommandLine.arguments.dropFirst().map { URL(fileURLWithPath: $0) }
let plan = try JSONDecoder().decode(Plan.self, from: Data(contentsOf: args[1]))
let app = NSApplication.shared
app.setActivationPolicy(.prohibited)

Task { @MainActor in
    var problems = [Int: [String]]()
    var next = 0
    // Several pages at a time. WebKit draws each in its own process.
    await withTaskGroup(of: Void.self) { group in
        for _ in 0..<6 {
            group.addTask { @MainActor in
                while next < plan.cases.count {
                    let mine = next
                    next += 1
                    problems[mine] = await render(plan.cases[mine], inspect: plan.inspect, from: args[0], to: args[2])
                }
            }
        }
    }
    for (index, item) in plan.cases.enumerated() {
        let found = problems[index] ?? []
        print("\(found.isEmpty ? "ok     " : "PROBLEM") \(item.name)")
        for problem in found { print("          \(problem)") }
    }
    let bad = problems.values.filter { !$0.isEmpty }.count
    print("\(plan.cases.count) pictures, \(bad) with problems")
    exit(bad == 0 ? 0 : 1)
}
DispatchQueue.main.asyncAfter(deadline: .now() + 55) {
    FileHandle.standardError.write(Data("stopped after 55 seconds\n".utf8))
    exit(2)
}
app.run()
