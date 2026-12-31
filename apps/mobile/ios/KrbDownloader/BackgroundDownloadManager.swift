import Foundation

/// iOS background URLSession coordinator respecting Apple's actual background
/// execution limits (does not promise unlimited background downloads).
final class BackgroundDownloadManager: NSObject, URLSessionDownloadDelegate {
    static let shared = BackgroundDownloadManager()
    static let sessionIdentifier = "studio.krb.downloader.background"

    private lazy var session: URLSession = {
        let config = URLSessionConfiguration.background(withIdentifier: Self.sessionIdentifier)
        config.isDiscretionary = false
        config.sessionSendsLaunchEvents = true
        return URLSession(configuration: config, delegate: self, delegateQueue: nil)
    }()

    func enqueue(url: URL) -> URLSessionDownloadTask? {
        guard let scheme = url.scheme?.lowercased(), scheme == "https" || scheme == "http" else {
            return nil
        }
        let task = session.downloadTask(with: url)
        task.resume()
        return task
    }

    func urlSession(
        _ session: URLSession,
        downloadTask: URLSessionDownloadTask,
        didFinishDownloadingTo location: URL
    ) {
        let fm = FileManager.default
        guard let docs = fm.urls(for: .documentDirectory, in: .userDomainMask).first else { return }
        let name = downloadTask.originalRequest?.url?.lastPathComponent ?? "download.bin"
        let dest = docs.appendingPathComponent(name)
        try? fm.removeItem(at: dest)
        try? fm.moveItem(at: location, to: dest)
    }
}
