import CoreGraphics
import Foundation

// Invoked serially by Rust's input thread. Keep the matching proximity events
// around each stroke so AppKit can associate tablet data with the stylus.
func postPencil(_ sample: PencilSample) {
    let bounds = CGDisplayBounds(CGMainDisplayID())
    let location = CGPoint(x: bounds.minX + CGFloat(sample.x) * (bounds.width - 1),
                           y: bounds.minY + CGFloat(sample.y) * (bounds.height - 1))
    let down = sample.phase == 1
    let up = sample.phase == 3
    let type: CGEventType = down ? .leftMouseDown : (up ? .leftMouseUp : .leftMouseDragged)
    let pressure = up ? 0 : Double(sample.pressure)

    func proximity(entering: Bool) {
        guard let event = CGEvent(source: nil) else { return }
        event.type = .tabletProximity
        event.location = location
        event.setIntegerValueField(.tabletProximityEventDeviceID, value: 1)
        event.setIntegerValueField(.tabletProximityEventTabletID, value: 1)
        event.setIntegerValueField(.tabletProximityEventPointerID, value: 1)
        event.setIntegerValueField(.tabletProximityEventPointerType, value: 1)
        event.setIntegerValueField(.tabletProximityEventEnterProximity, value: entering ? 1 : 0)
        event.post(tap: .cghidEventTap)
    }

    if down {
        CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: location,
                mouseButton: .left)?.post(tap: .cghidEventTap)
        if sample.mouse == 0 { proximity(entering: true) }
    }
    guard let event = CGEvent(mouseEventSource: nil, mouseType: type,
                              mouseCursorPosition: location, mouseButton: .left) else { return }
    event.setIntegerValueField(.mouseEventClickState, value: 1)
    if sample.mouse == 0 {
        event.setIntegerValueField(.mouseEventSubtype, value: 1)
        event.setDoubleValueField(.mouseEventPressure, value: pressure)
        event.setIntegerValueField(.tabletEventDeviceID, value: 1)
        event.setIntegerValueField(.tabletEventPointX, value: Int64(sample.x * 65535))
        event.setIntegerValueField(.tabletEventPointY, value: Int64((1 - sample.y) * 65535))
        event.setIntegerValueField(.tabletEventPointButtons, value: up ? 0 : 1)
        event.setDoubleValueField(.tabletEventPointPressure, value: pressure)
        event.setDoubleValueField(.tabletEventTiltX, value: Double(sample.tiltX) / 90)
        event.setDoubleValueField(.tabletEventTiltY, value: -Double(sample.tiltY) / 90)
    }
    event.post(tap: .cghidEventTap)
    if up && sample.mouse == 0 { proximity(entering: false) }
}
