import SwiftUI
import UIKit
import Network
import Darwin

private func wifiAddress() -> String? {
    var list: UnsafeMutablePointer<ifaddrs>?
    guard getifaddrs(&list) == 0 else { return nil }
    defer { freeifaddrs(list) }
    var current = list
    while let item = current {
        let interface = item.pointee
        current = interface.ifa_next
        guard String(cString: interface.ifa_name) == "en0",
              let address = interface.ifa_addr,
              address.pointee.sa_family == UInt8(AF_INET) else { continue }
        var buffer = [CChar](repeating: 0, count: Int(NI_MAXHOST))
        if getnameinfo(address, socklen_t(address.pointee.sa_len), &buffer,
                       socklen_t(buffer.count), nil, 0, NI_NUMERICHOST) == 0 {
            return String(cString: buffer)
        }
    }
    return nil
}

private func display(_ handle: OpaquePointer?, _ bytes: UnsafePointer<UInt8>?, _ size: Int) {
    guard let bytes, size > 1 else { return }
    autoreleasepool {
        let data = Data(bytes: bytes, count: size)
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              CGImageSourceGetType(source) as String? == "public.jpeg" else { return }
        let options: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceThumbnailMaxPixelSize: 1920,
            kCGImageSourceShouldCacheImmediately: true
        ]
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { return }
        DispatchQueue.main.sync {
            Viewer.shared.show(UIImage(cgImage: image), from: handle)
        }
    }
}

private final class Viewer: ObservableObject {
    static let shared = Viewer()
    @Published var usb = false
    @Published var address: String?
    @Published var code: UInt32 = 0
    @Published var frame: UIImage?
    @Published var message = ""
    @Published var listening = false
    private let worker = DispatchQueue(label: "Mirror.receiver", qos: .userInitiated)
    private let monitor = NWPathMonitor()
    private var active: OpaquePointer?
    private var foreground = false

    private init() {
        monitor.pathUpdateHandler = { _ in
            DispatchQueue.main.async { self.address = wifiAddress() }
        }
        monitor.start(queue: DispatchQueue(label: "Mirror.network"))
    }

    func activate() {
        guard !foreground else { return }
        foreground = true
        address = wifiAddress()
        start()
    }

    func suspend() {
        foreground = false
        stop()
    }

    func stop() {
        if let active { mirror_stop(active) }
        active = nil
        listening = false
        frame = nil
        code = 0
        UIApplication.shared.isIdleTimerDisabled = false
    }

    func show(_ image: UIImage, from handle: OpaquePointer?) {
        guard let active, active == handle else { return }
        frame = image
        UIApplication.shared.isIdleTimerDisabled = true
    }

    func send(_ event: PencilSample) {
        if let active, frame != nil { mirror_pencil(active, event) }
    }

    func start(_ notice: String = "") {
        stop()
        guard foreground, let handle = mirror_create() else { return }
        message = notice
        active = handle
        listening = true
        code = UInt32.random(in: 100000...999999)
        let token = UInt(bitPattern: handle)
        worker.async { [code, usb] in
            let receiver = OpaquePointer(bitPattern: token)!
            let status = mirror_run(receiver, code, usb, display)
            // Finish on the main queue before the next session's first frame.
            DispatchQueue.main.sync {
                defer { mirror_destroy(receiver) }
                guard self.active == receiver else { return }
                self.active = nil
                if status == -1 {
                    self.stop()
                    self.message = "Couldn’t open the connection. Try again."
                } else {
                    self.start(status == -2 ? "Pairing failed. Use the new code below." : "Session ended. You can pair again.")
                }
            }
        }
    }
}

private struct Pairing: View {
    @ObservedObject var viewer: Viewer

    var body: some View {
        VStack(spacing: 24) {
            Image(systemName: "rectangle.on.rectangle")
                .font(.system(size: 52, weight: .medium))
                .foregroundStyle(.mint)
            Text("Mirror").font(.system(size: 42, weight: .bold, design: .rounded))
            Picker("Connection", selection: $viewer.usb) {
                Text("Wi-Fi").tag(false)
                Text("USB cable").tag(true)
            }
            .pickerStyle(.segmented)
            .onChange(of: viewer.usb) { _ in viewer.start() }
            Text(viewer.usb
                 ? "Connect the iPad to your computer and tap Trust. Open the sender and enter usb."
                 : "Join the same Wi-Fi network as your computer. Open the sender and enter this iPad’s address.")
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if !viewer.message.isEmpty {
                Text(viewer.message).foregroundStyle(.orange).multilineTextAlignment(.center)
            }
            if viewer.listening {
                VStack(spacing: 14) {
                    if !viewer.usb {
                        Text("iPad address").foregroundStyle(.secondary)
                        Text(viewer.address ?? "Waiting for Wi-Fi")
                            .font(.title2.monospaced()).textSelection(.enabled)
                        Divider().padding(.vertical, 4)
                    }
                    Text("Pairing code").foregroundStyle(.secondary)
                    Text(String(viewer.code))
                        .font(.system(size: 54, weight: .semibold, design: .rounded))
                        .monospacedDigit().tracking(5).minimumScaleFactor(0.5).lineLimit(1)
                        .foregroundStyle(.mint)
                }
                .frame(maxWidth: .infinity)
                .padding(24)
                .background(.white.opacity(0.07), in: RoundedRectangle(cornerRadius: 24))
                Text("Write with Apple Pencil. Tap with two fingers to switch modes or disconnect.")
                    .font(.footnote).multilineTextAlignment(.center).foregroundStyle(.secondary)
            }
            Button { viewer.start() } label: {
                Label(viewer.listening ? "New code" : "Try again", systemImage: "arrow.clockwise")
            }.buttonStyle(.bordered).controlSize(.large)
        }
        .padding(28).frame(maxWidth: 490)
    }
}

private struct Screen: View {
    @ObservedObject var viewer = Viewer.shared
    @Environment(\.scenePhase) private var phase
    @State private var controls = false
    @State private var mode = PencilMode.pen

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()
            if let image = viewer.frame {
                DesktopSurface(image: image, mode: mode, send: viewer.send) {
                    controls.toggle()
                }
                .ignoresSafeArea()
                .onDisappear { controls = false }
                if controls {
                    VStack(spacing: 12) {
                        Picker("Apple Pencil", selection: $mode) {
                            ForEach(PencilMode.allCases, id: \.self) { option in
                                Text(option.rawValue).tag(option)
                            }
                        }.pickerStyle(.segmented)
                        HStack {
                            Button("Disconnect", role: .destructive) {
                                viewer.start("Disconnected.")
                            }
                            Spacer()
                            Button("Done") { controls = false }.buttonStyle(.borderedProminent)
                        }
                    }
                    .frame(maxWidth: 350).padding()
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 20))
                    .padding().frame(maxHeight: .infinity, alignment: .top)
                }
            } else {
                LinearGradient(colors: [Color(red: 0.06, green: 0.16, blue: 0.19), .black],
                               startPoint: .topLeading, endPoint: .bottomTrailing).ignoresSafeArea()
                ViewThatFits(in: .vertical) {
                    Pairing(viewer: viewer)
                    ScrollView { Pairing(viewer: viewer) }
                }
            }
        }
        .preferredColorScheme(.dark).tint(.mint)
        .statusBarHidden(viewer.frame != nil)
        .onAppear { if phase == .active { viewer.activate() } }
        .onChange(of: phase) { value in
            if value == .active { viewer.activate() }
            if value == .background { viewer.suspend() }
        }
    }
}

@main
struct MirrorApp: App {
    var body: some Scene {
        WindowGroup { Screen() }
    }
}
