import AppKit
import MetalKit

private final class Caption: NSView {
  let label = NSTextField(labelWithString: "")
  override init(frame: NSRect) {
    super.init(frame: frame)
    wantsLayer = true
    layer?.backgroundColor = NSColor(white: 0.045, alpha: 0.84).cgColor
    layer?.cornerRadius = 13
    label.textColor = .white
    label.font = .systemFont(ofSize: 12, weight: .medium)
    label.lineBreakMode = .byTruncatingTail
    addSubview(label)
  }
  required init?(coder: NSCoder) { nil }
  override func hitTest(_ point: NSPoint) -> NSView? { nil }
  func show(_ text: String, in area: CGRect, top: Bool) {
    if label.stringValue != text { label.stringValue = text }
    let width = min(area.width - 40, ceil(label.intrinsicContentSize.width) + 28)
    frame = NSRect(
      x: top ? 18 : (area.width - width) / 2, y: top ? area.height - 48 : 22, width: width,
      height: 30)
    label.frame = bounds.insetBy(dx: 14, dy: 7)
  }
}

private final class WalkApp: NSObject, NSApplicationDelegate, MTKViewDelegate {
  private let root, file: URL
  private var window: NSWindow!
  private var view: WalkView!
  private var renderer: WalkRenderer!
  private var live: LiveFeed!
  private let status = Caption(), help = Caption()
  private var message = "waiting"
  private var showHUD = true, loaded = false
  private var stats = false
  private var phone = ProcessInfo.processInfo.environment["MW_PHONE"] != "0"
  private var handheld = Handheld()
  private let start = CACurrentMediaTime()
  private var sampledAt: Double = 0
  private var gpu = ""
  private var lastTime = CACurrentMediaTime()
  private let slots = DispatchSemaphore(value: 2)

  init(root: URL, file: URL) {
    self.root = root
    self.file = file
  }

  private func menu() {
    let bar = NSMenu()
    let app = NSMenu(title: "Meshwright Walk")
    bar.addItem(withTitle: "", action: nil, keyEquivalent: "").submenu = app
    app.addItem(
      withTitle: "Quit Meshwright Walk", action: #selector(NSApplication.terminate(_:)),
      keyEquivalent: "q")
    let controls = NSMenu(title: "View")
    bar.addItem(withTitle: "", action: nil, keyEquivalent: "").submenu = controls
    controls.addItem(withTitle: "Reconnect", action: #selector(reconnect), keyEquivalent: "r")
      .target = self
    let full = controls.addItem(
      withTitle: "Toggle Full Screen", action: #selector(NSWindow.toggleFullScreen(_:)),
      keyEquivalent: "f")
    full.keyEquivalentModifierMask = [.control, .command]
    controls.addItem(
      withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
    NSApp.mainMenu = bar
  }
  @objc private func reconnect() {
    message = "waiting"
    live.start()
  }
  func applicationDidFinishLaunching(_ notification: Notification) {
    do {
      guard let device = MTLCreateSystemDefaultDevice() else {
        throw WalkError("Metal unavailable")
      }
      renderer = try WalkRenderer(
        device, shader: root.appendingPathComponent("viewer/walk/Room.metal"))
      live = LiveFeed(root: root, file: file, device: device)
      menu()
      let area = NSScreen.main?.visibleFrame.size ?? CGSize(width: 1440, height: 900)
      let width = min(1440, min(area.width * 0.9, area.height * 1.48))
      let rect = NSRect(x: 0, y: 0, width: width, height: width * 9 / 16)
      window = NSWindow(
        contentRect: rect, styleMask: [.titled, .resizable, .closable, .miniaturizable],
        backing: .buffered, defer: false)
      window.isReleasedWhenClosed = false
      window.title = "Meshwright Walk  ·  " + file.deletingPathExtension().lastPathComponent
      window.minSize = NSSize(width: 540, height: 360)
      window.collectionBehavior = [.fullScreenPrimary]
      window.backgroundColor = NSColor(white: 0.05, alpha: 1)
      view = WalkView(frame: rect, device: device)
      view.colorPixelFormat = .bgra8Unorm_srgb
      view.colorspace = CGColorSpace(name: CGColorSpace.sRGB)
      view.autoResizeDrawable = false
      view.delegate = self
      view.onAction = { [weak self] action in
        guard let self else { return }
        if action == "hud" { self.showHUD.toggle() }
        if action == "phone" {
          self.phone.toggle()
          self.handheld = Handheld()
        }
        if action == "stats" {
          self.stats.toggle()
          self.sampledAt = 0
        }
      }
      window.contentView = view
      view.addSubview(status)
      view.addSubview(help)
      window.center()
      window.makeKeyAndOrderFront(nil)
      window.makeFirstResponder(view)
      NSApp.activate(ignoringOtherApps: true)
      live.onStatus = { [weak self] msg in self?.message = msg }
      live.onScene = { [weak self] scene in
        guard let self else { return }
        self.view.setBounds(scene.bounds)
        self.renderer.update(scene)
        self.loaded = true
      }
      live.start()
    } catch {
      NSAlert(error: error).runModal()
      NSApp.terminate(nil)
    }
  }
  func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
  func applicationWillTerminate(_ notification: Notification) {
    view?.releaseLook()
    live?.stop()
  }

  private func updateHUD() {
    let live = message == "live"
    let pending = message == "building" || message == "waiting"
    let title: String
    if live {
      let mode = view.flying ? "Fly" : "Walk"
      title =
        stats
        ? "\(renderer.renderMode)   ·   \(renderer.draws) draws   ·   \(renderer.triangles / 1000)k triangles   ·   \(gpu)   ·   \(self.live.buildMS) ms build"
        : mode + (phone ? "   /   Phone" : "   /   Steady") + "   /   Live"
    } else if pending {
      title = loaded ? "Updating room…" : "Preparing room…"
    } else {
      title = (loaded ? "Last good scene   ·   " : "") + String(message.prefix(160))
    }
    status.isHidden = live && !stats && (!showHUD || view.looking)
    status.label.textColor =
      live
      ? NSColor(red: 0.69, green: 0.97, blue: 0.83, alpha: 1) : (pending ? .white : .systemOrange)
    if !status.isHidden { status.show(title, in: view.bounds, top: true) }
    let prompt = view.prompt
    help.isHidden = !loaded || !showHUD || (view.looking && prompt == nil)
    if !help.isHidden {
      let mode = view.flying ? "Q/E altitude   ·   T walk" : "Q/E height   ·   C crouch   ·   T fly"
      let actions = livingRoomOnly ? "1–5 views   ·   B bedside" : "F doors"
      help.show(
        prompt
          ?? ("Click to look   ·   WARS move   ·   \(actions)   ·   Right-click zoom   ·   " + mode
            + "   ·   V camera   ·   Esc release"),
        in: view.bounds, top: false)
    }
  }

  func mtkView(_ view: MTKView, drawableSizeWillChange size: CGSize) {}
  func draw(in surface: MTKView) {
    let now = CACurrentMediaTime()
    defer { lastTime = now }
    updateHUD()
    guard loaded, surface.bounds.width > 0, surface.bounds.height > 0 else { return }
    view.step(Float(now - lastTime))
    renderer.setDoors(view.doors)
    let hz = min(window.screen?.maximumFramesPerSecond ?? 60, phone ? (window.isKeyWindow ? 60 : 15) : 120)
    if surface.preferredFramesPerSecond != hz { surface.preferredFramesPerSecond = hz }
    let size = surface.bounds.size
    let scale = min(window.backingScaleFactor, sqrt(8_294_400 / (size.width * size.height)))
    let pixels = CGSize(width: round(size.width * scale), height: round(size.height * scale))
    // Keep a single temporal scaler during the drag. Rebuild once at the final size.
    if surface.drawableSize != pixels && !surface.inLiveResize { surface.drawableSize = pixels }
    let yaw = view.yaw
    let pitch = view.pitch
    let dir = V(sin(yaw) * cos(pitch), sin(pitch), -cos(yaw) * cos(pitch))
    let pose = phone
      ? handheld.sample(eye: view.eye, dir: dir, seconds: now - start, zoom: view.zoom, walking: !view.flying)
      : Handheld.Pose(eye: view.eye, dir: dir)
    renderer.touch(eye: pose.eye, dir: pose.dir, down: view.pressing, dt: Float(now - lastTime))
    guard phone || !renderer.settled(eye: pose.eye, dir: pose.dir, size: pixels, zoom: view.zoom),
      slots.wait(timeout: .now()) == .success
    else { return }
    let sample = now - sampledAt > 0.3
    if sample { sampledAt = now }
    guard let drawable = surface.currentDrawable,
      renderer.draw(
        drawable.texture, eye: pose.eye, dir: pose.dir, zoom: view.zoom, phoneRoll: pose.roll,
        drawable: drawable,
        finished: { [weak self, slots] command in
          slots.signal()
          if sample {
            let time = (command.gpuEndTime - command.gpuStartTime) * 1000
            DispatchQueue.main.async { self?.gpu = String(format: "%.2f ms GPU", time) }
          }
        }) != nil
    else {
      slots.signal()
      return
    }
  }
}

private let environment = ProcessInfo.processInfo.environment
private let root = URL(
  fileURLWithPath: Bundle.main.object(forInfoDictionaryKey: "MWRoot") as? String
    ?? FileManager.default.currentDirectoryPath, isDirectory: true)
private let file = URL(
  fileURLWithPath: environment["MW_WALK_SOURCE"]
    ?? (Bundle.main.object(forInfoDictionaryKey: "MWSource") as? String
      ?? "examples/LivingRoom.mesh"),
  relativeTo: root)
// Both the window and the GPU regression runner use the selected entry point.
let livingRoomOnly = file.lastPathComponent == "LivingRoom.mesh"
private let args = CommandLine.arguments
if args.count > 1 && args[1] == "--probe" {
  do {
    let width = args.count > 3 ? Int(args[3]) ?? 0 : 1920
    let changes = args.count > 4 ? Int(args[4]) ?? 0 : 1
    guard args.count >= 3, (320...5120).contains(width), changes > 0 else {
      throw WalkError("Usage: --probe OUTPUT [WIDTH] [REVISIONS]")
    }
    try probe(
      root: root, file: file, output: URL(fileURLWithPath: args[2]), width: width, changes: changes)
  } catch {
    fputs(error.localizedDescription + "\n", stderr)
    exit(1)
  }
} else {
  let app = NSApplication.shared
  let delegate = WalkApp(root: root, file: file)
  app.setActivationPolicy(.regular)
  app.delegate = delegate
  withExtendedLifetime(delegate) { app.run() }
}
