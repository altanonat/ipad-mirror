import CoreImage
import Foundation
import ScreenCaptureKit

final class ScreenSender: NSObject, SCStreamOutput, SCStreamDelegate {
    let queue = DispatchQueue(label: "Mirror.capture")
    private let context = CIContext(options: [.cacheIntermediates: false])
    private let colorSpace = CGColorSpaceCreateDeviceRGB()
    private let connection: OpaquePointer
    private var lastSend = DispatchTime.now()
    private let heartbeat: DispatchSourceTimer
    private let interrupt: DispatchSourceSignal

    init(_ connection: OpaquePointer) {
        self.connection = connection
        heartbeat = DispatchSource.makeTimerSource(queue: queue)
        signal(SIGINT, SIG_IGN)
        interrupt = DispatchSource.makeSignalSource(signal: SIGINT, queue: queue)
        super.init()
        interrupt.setEventHandler { [weak self] in self?.finish(0) }
        interrupt.resume()
        heartbeat.schedule(deadline: .now() + 1, repeating: 1)
        heartbeat.setEventHandler { [weak self] in
            guard let self, DispatchTime.now().uptimeNanoseconds - lastSend.uptimeNanoseconds > 1_000_000_000 else { return }
            // ScreenCaptureKit may stop producing frames on a static display.
            send(Data([0]))
        }
        heartbeat.resume()
    }

    private func send(_ data: Data) {
        let ok = data.withUnsafeBytes { bytes in
            mirror_send(connection, bytes.bindMemory(to: UInt8.self).baseAddress, data.count)
        }
        if !ok {
            print("iPad disconnected.")
            finish(0)
        }
        lastSend = .now()
    }

    private func finish(_ status: Int32) -> Never {
        mirror_close(connection)
        exit(status)
    }

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .screen, sample.isValid,
              let metadata = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false)
                as? [[SCStreamFrameInfo: Any]],
              let status = metadata.first?[.status] as? Int,
              status == SCFrameStatus.complete.rawValue,
              let pixelBuffer = sample.imageBuffer else { return }
        let quality = CIImageRepresentationOption(rawValue: kCGImageDestinationLossyCompressionQuality as String)
        guard let jpeg = context.jpegRepresentation(of: CIImage(cvPixelBuffer: pixelBuffer),
                colorSpace: colorSpace, options: [quality: 0.74]) else { return }
        send(jpeg)
    }

    func stream(_ stream: SCStream, didStopWithError error: Error) {
        print("Screen recording stopped. \(error.localizedDescription)")
        queue.async { self.finish(1) }
    }
}

@main
struct MacMirror {
    static func main() async {
        do {
            let content = try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true)
            guard let display = content.displays.first(where: { $0.displayID == CGMainDisplayID() }) else {
                print("No primary display found.")
                exit(1)
            }
            if !CGPreflightPostEventAccess() && !CGRequestPostEventAccess() {
                print("For Pencil control, enable Accessibility for your terminal in System Settings → Privacy & Security, then restart it. You can still view the desktop.")
            }
            guard let connection = mirror_connect(postPencil) else { exit(1) }
            let output = ScreenSender(connection)
            let filter = SCContentFilter(display: display, excludingWindows: [])
            let config = SCStreamConfiguration()
            let scale = min(1, 1920.0 / Double(max(display.width, display.height)))
            config.width = Int(Double(display.width) * scale)
            config.height = Int(Double(display.height) * scale)
            config.showsCursor = true
            config.minimumFrameInterval = CMTime(value: 1, timescale: 24)
            config.queueDepth = 3
            let stream = SCStream(filter: filter, configuration: config, delegate: output)
            try stream.addStreamOutput(output, type: .screen, sampleHandlerQueue: output.queue)
            try await stream.startCapture()
            while true {
                try await Task.sleep(nanoseconds: 1_000_000_000)
                withExtendedLifetime((stream, output)) {}
            }
        } catch {
            print("Allow Screen Recording for your terminal in System Settings → Privacy & Security, then reopen it. \(error.localizedDescription)")
            exit(1)
        }
    }
}
