import UIKit
import WebKit

/// The app is the one at this address, on the whole screen, as on Android: it
/// is up to date without installing it again.
private let site = URL(string: "https://app.xero.lol/")!

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    var window: UIWindow?

    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        let window = UIWindow(frame: UIScreen.main.bounds)
        window.rootViewController = SiteController()
        window.makeKeyAndVisible()
        self.window = window
        return true
    }
}

final class SiteController: UIViewController, WKNavigationDelegate, WKUIDelegate {
    private lazy var web: WKWebView = {
        let settings = WKWebViewConfiguration()
        // Together with WKAppBoundDomains: no other site opens in here.
        settings.limitsNavigationsToAppBoundDomains = true
        settings.allowsInlineMediaPlayback = true
        settings.applicationNameForUserAgent = "FogatApp"
        let web = WKWebView(frame: .zero, configuration: settings)
        web.navigationDelegate = self
        web.uiDelegate = self
        web.isOpaque = false
        web.backgroundColor = .clear
        // The page already leaves room for the notch.
        web.scrollView.contentInsetAdjustmentBehavior = .never
        web.scrollView.bounces = false
        return web
    }()

    private lazy var failure: UIStackView = {
        let text = UILabel()
        text.text = NSLocalizedString("offline", comment: "")
        text.textAlignment = .center
        text.numberOfLines = 0
        text.font = .preferredFont(forTextStyle: .body)
        text.adjustsFontForContentSizeCategory = true
        let retry = UIButton(type: .system)
        retry.setTitle(NSLocalizedString("retry", comment: ""), for: .normal)
        retry.titleLabel?.font = .preferredFont(forTextStyle: .headline)
        retry.addTarget(self, action: #selector(load), for: .touchUpInside)
        let stack = UIStackView(arrangedSubviews: [text, retry])
        stack.axis = .vertical
        stack.spacing = 16
        stack.isHidden = true
        return stack
    }()

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = UIColor(named: "Background")
        for child in [web, failure] {
            child.translatesAutoresizingMaskIntoConstraints = false
            view.addSubview(child)
        }
        NSLayoutConstraint.activate([
            web.topAnchor.constraint(equalTo: view.topAnchor),
            web.bottomAnchor.constraint(equalTo: view.bottomAnchor),
            web.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            web.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            failure.centerYAnchor.constraint(equalTo: view.centerYAnchor),
            failure.leadingAnchor.constraint(equalTo: view.layoutMarginsGuide.leadingAnchor, constant: 16),
            failure.trailingAnchor.constraint(equalTo: view.layoutMarginsGuide.trailingAnchor, constant: -16),
        ])
        load()
    }

    @objc private func load() {
        failure.isHidden = true
        web.isHidden = false
        web.load(URLRequest(url: site))
    }

    private func isOurs(_ url: URL?) -> Bool {
        url?.scheme == "https" && url?.host == site.host
    }

    /// Signing in with Discord leaves the page and comes back to it. What
    /// Discord shows inside its own page, like its check for robots, stays there.
    private func isSignIn(_ action: WKNavigationAction, from page: URL?) -> Bool {
        let hosts = ["discord.com", "auth.xero.lol"]
        guard let url = action.request.url, url.scheme == "https" else { return false }
        if let frame = action.targetFrame, !frame.isMainFrame { return page?.host == "discord.com" }
        return hosts.contains(url.host ?? "")
    }

    // MARK: - Navigation

    func webView(
        _ webView: WKWebView,
        decidePolicyFor action: WKNavigationAction,
        decisionHandler: @escaping (WKNavigationActionPolicy) -> Void
    ) {
        if isOurs(action.request.url) || isSignIn(action, from: webView.url) {
            return decisionHandler(.allow)
        }
        // Only a web page, and only if it was touched, goes to the browser.
        if action.navigationType == .linkActivated, let url = action.request.url, url.scheme == "https" {
            UIApplication.shared.open(url)
        }
        decisionHandler(.cancel)
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        if (error as NSError).code == NSURLErrorCancelled { return }
        web.isHidden = true
        failure.isHidden = false
    }

    /// The system ends the page to save memory; it comes back as it was.
    func webViewWebContentProcessDidTerminate(_ webView: WKWebView) {
        webView.reload()
    }

    // MARK: - Camera, to read the QR code

    func webView(
        _ webView: WKWebView,
        requestMediaCapturePermissionFor origin: WKSecurityOrigin,
        initiatedByFrame frame: WKFrameInfo,
        type: WKMediaCaptureType,
        decisionHandler: @escaping (WKPermissionDecision) -> Void
    ) {
        // The phone itself still asks the person the first time.
        let ours = origin.protocol == "https" && origin.host == site.host && frame.isMainFrame
        decisionHandler(ours && type == .camera ? .grant : .deny)
    }
}
