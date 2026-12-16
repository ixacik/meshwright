import Foundation
import Metal

struct WalkError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}

final class LiveFeed {
    private let worker = DispatchQueue(label: "Meshwright.Live", qos: .userInitiated)
    private var process: Process?
    private var input: Pipe?
    private var generation = 0
    var onStatus: (String) -> Void = { _ in }
    var onScene: (WalkScene) -> Void = { _ in }
    let root: URL
    let file: URL
    let device: MTLDevice

    init(root: URL, file: URL, device: MTLDevice) {
        self.root = root; self.file = file; self.device = device
    }

    func stop() {
        generation += 1
        input?.fileHandleForWriting.closeFile()
        input = nil
        if let p = process, p.isRunning { p.terminate() }
        process = nil
    }
    func start() {
        stop()
        let current = generation
        let child = Process(), outPipe = Pipe(), inPipe = Pipe()
        child.executableURL = URL(fileURLWithPath:"/usr/bin/env")
        var environment = ProcessInfo.processInfo.environment
        environment["PATH"] = (environment["PATH"] ?? "") + ":/opt/homebrew/bin:/usr/local/bin"
        child.environment = environment
        child.currentDirectoryURL = root
        child.arguments = ["node", "viewer/walk/feed.mjs", file.path]
        child.standardOutput = outPipe
        child.standardInput = inPipe
        do { try child.run() } catch { onStatus(error.localizedDescription); return }
        process = child
        input = inPipe
        worker.async { [weak self, device] in
            let loader = SceneLoader(device:device)
            let stream = outPipe.fileHandleForReading
            func read(_ size: Int) throws -> Data {
                var data = Data()
                data.reserveCapacity(size)
                while data.count < size {
                    guard let chunk = try stream.read(upToCount:size-data.count), !chunk.isEmpty
                    else { throw WalkError("Live compiler disconnected. Press ⌘R to reconnect.") }
                    data.append(chunk)
                }
                return data
            }
            do {
                while true {
                    let count = Int(try read(4).withUnsafeBytes { $0.loadUnaligned(as:UInt32.self) })
                    guard count > 0 && count < 1<<30 else { throw WalkError("Invalid live frame size") }
                    try autoreleasepool {
                        let data = try read(count)
                        guard let split = data.firstIndex(of:10),
                              let header = try JSONSerialization.jsonObject(with:data.prefix(split)) as? [String:Any],
                              let state = header["state"] as? String else { throw WalkError("Invalid live status") }
                        let scene = state == "live" ? try loader.load(data.subdata(in:split+1..<count)) : nil
                        let status = header["error"] as? String ?? state
                        DispatchQueue.main.async { [weak self] in
                            guard let self, self.generation == current else { return }
                            if let scene { self.onScene(scene) }
                            self.onStatus(status)
                        }
                    }
                }
            } catch {
                if child.isRunning { child.terminate() }
                DispatchQueue.main.async { [weak self] in
                    guard let self, self.generation == current else { return }
                    self.onStatus(error.localizedDescription)
                }
            }
        }
    }
}
