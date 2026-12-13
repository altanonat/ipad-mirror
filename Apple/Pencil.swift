import SwiftUI
import UIKit
import AVFoundation

enum PencilMode: String, CaseIterable {
    case pen = "Pen"
    case mouse = "Mouse"
    case view = "View only"
}

struct DesktopSurface: UIViewRepresentable {
    let image: UIImage
    let mode: PencilMode
    let send: (PencilSample) -> Void
    let toggleControls: () -> Void

    func makeUIView(context: Context) -> PencilSurface {
        PencilSurface(frame: .zero)
    }

    func updateUIView(_ view: PencilSurface, context: Context) {
        if view.mode != mode || image.size != view.image?.size { view.finish() }
        view.image = image
        view.mode = mode
        view.send = send
        view.toggleControls = toggleControls
    }

    static func dismantleUIView(_ view: PencilSurface, coordinator: ()) {
        view.finish()
    }
}

final class PencilSurface: UIImageView {
    var mode = PencilMode.pen
    var send: ((PencilSample) -> Void)?
    var toggleControls: (() -> Void)?
    private var pencil: UITouch?
    private var latest: PencilSample?
    private var estimate: NSNumber?
    private var previousBounds = CGRect.zero

    override init(frame: CGRect) {
        super.init(frame: frame)
        contentMode = .scaleAspectFit
        isUserInteractionEnabled = true
        isMultipleTouchEnabled = true
        accessibilityLabel = "Mirrored desktop. Tap with two fingers for controls."
        let menu = UITapGestureRecognizer(target: self, action: #selector(menuTapped))
        menu.numberOfTouchesRequired = 2
        menu.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
        menu.cancelsTouchesInView = false
        addGestureRecognizer(menu)
    }

    required init?(coder: NSCoder) { fatalError("Use init()") }

    override var intrinsicContentSize: CGSize {
        CGSize(width: UIView.noIntrinsicMetric, height: UIView.noIntrinsicMetric)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if bounds != previousBounds { finish() }
        previousBounds = bounds
    }

    @objc private func menuTapped() {
        if pencil == nil { toggleControls?() }
    }

    private func sample(_ touch: UITouch, phase: UInt8) {
        guard let image, mode != .view else { return }
        let rect = AVMakeRect(aspectRatio: image.size, insideRect: bounds)
        let point = touch.preciseLocation(in: self)
        guard rect.width > 0, rect.height > 0, rect.contains(point) else {
            finish()
            return
        }

        let direction = touch.azimuthUnitVector(in: self)
        let altitude = touch.altitudeAngle
        func tilt(_ component: CGFloat) -> Float {
            Float(atan2(component * cos(altitude), sin(altitude)) * 180 / .pi)
        }
        let force = touch.maximumPossibleForce > 0 && touch.force > 0
            ? Float(touch.force / touch.maximumPossibleForce) : latest?.pressure ?? 0.5
        let event = PencilSample(
            x: Float((point.x - rect.minX) / rect.width),
            y: Float((point.y - rect.minY) / rect.height),
            pressure: force, tiltX: tilt(direction.dx), tiltY: tilt(direction.dy),
            phase: phase, mouse: mode == .mouse ? 1 : 0)
        latest = event
        estimate = touch.estimatedPropertiesExpectingUpdates.isEmpty ? nil : touch.estimationUpdateIndex
        send?(event)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard mode != .view, pencil == nil, let touch = touches.first(where: { $0.type == .pencil }) else { return }
        pencil = touch
        sample(touch, phase: 1)
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let active = pencil, touches.contains(active) else { return }
        for touch in event?.coalescedTouches(for: active) ?? [active] {
            if pencil == nil { break }
            sample(touch, phase: 2)
        }
    }

    override func touchesEstimatedPropertiesUpdated(_ touches: Set<UITouch>) {
        // A late update for an earlier point must never drag the cursor backwards.
        guard pencil != nil, let estimate,
              let touch = touches.first(where: { $0.type == .pencil && $0.estimationUpdateIndex == estimate }) else { return }
        sample(touch, phase: 2)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let active = pencil, touches.contains(active) else { return }
        sample(active, phase: 2)
        finish()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        if let active = pencil, touches.contains(active) { finish() }
    }

    func finish() {
        if var end = latest {
            end.phase = 3
            end.pressure = 0
            send?(end)
        }
        latest = nil
        pencil = nil
        estimate = nil
    }
}
