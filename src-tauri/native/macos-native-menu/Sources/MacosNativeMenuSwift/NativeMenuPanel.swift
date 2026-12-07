import AppKit
import SwiftUI

enum NativeMenuPanelMetrics {
    static let width: CGFloat = NativeMenuLayout.width
    static let cornerRadius: CGFloat = 12
    static let verticalGap: CGFloat = 4
    static let screenEdgeMargin: CGFloat = 8
    static let minVisibleHeight: CGFloat = 180
    static let fallbackMenuBarThickness: CGFloat = 24
    static let statusButtonHitTolerance: CGFloat = 4
}

struct NativeMenuScreenGeometry: Equatable {
    let frame: NSRect
    let visibleFrame: NSRect
}

struct NativeMenuPanelFrameResult: Equatable {
    let frame: NSRect
    let isScrollable: Bool
}

enum NativeMenuPanelLayout {
    static func menuBarBottom(
        for screen: NativeMenuScreenGeometry,
        buttonHeight: CGFloat,
        systemThickness: CGFloat
    ) -> CGFloat {
        let reservedMenuBarHeight = max(0, screen.frame.maxY - screen.visibleFrame.maxY)
        let effectiveHeight = max(
            reservedMenuBarHeight,
            buttonHeight,
            systemThickness,
            NativeMenuPanelMetrics.fallbackMenuBarThickness
        )
        return screen.frame.maxY - effectiveHeight
    }

    static func maxPanelHeight(topY: CGFloat, screen: NativeMenuScreenGeometry) -> CGFloat {
        let minBottomY = screen.visibleFrame.minY + NativeMenuPanelMetrics.screenEdgeMargin
        return max(NativeMenuPanelMetrics.minVisibleHeight, floor(topY - minBottomY))
    }

    static func panelFrame(
        anchorRect: NSRect,
        contentHeight: CGFloat,
        panelWidth: CGFloat = NativeMenuPanelMetrics.width,
        isRightToLeft: Bool,
        screen: NativeMenuScreenGeometry,
        systemMenuBarThickness: CGFloat
    ) -> NativeMenuPanelFrameResult {
        let fallbackMenuBarBottom = Self.menuBarBottom(
            for: screen,
            buttonHeight: anchorRect.height,
            systemThickness: systemMenuBarThickness
        )
        let anchorBottomY: CGFloat
        if anchorRect.height > 0,
           anchorRect.minY >= screen.frame.minY,
           anchorRect.minY <= screen.frame.maxY - 16
        {
            anchorBottomY = min(anchorRect.minY, screen.visibleFrame.maxY)
        } else {
            anchorBottomY = fallbackMenuBarBottom
        }

        let topY = anchorBottomY - NativeMenuPanelMetrics.verticalGap
        let maxHeight = Self.maxPanelHeight(topY: topY, screen: screen)
        let measuredHeight = ceil(max(contentHeight, 1))
        let height = min(measuredHeight, maxHeight)
        let isScrollable = measuredHeight > maxHeight

        let rawX = isRightToLeft ? (anchorRect.maxX - panelWidth) : anchorRect.minX
        let x = Self.clampedHorizontalOrigin(rawX: rawX, panelWidth: panelWidth, screen: screen)
        let y = topY - height

        return NativeMenuPanelFrameResult(
            frame: NSRect(
                x: round(x),
                y: round(y),
                width: panelWidth,
                height: height
            ),
            isScrollable: isScrollable
        )
    }

    static func resizedFrame(
        currentFrame: NSRect,
        contentHeight: CGFloat,
        screen: NativeMenuScreenGeometry
    ) -> NativeMenuPanelFrameResult {
        let topY = currentFrame.maxY
        let maxHeight = Self.maxPanelHeight(topY: topY, screen: screen)
        let measuredHeight = ceil(max(contentHeight, 1))
        let height = min(measuredHeight, maxHeight)
        let isScrollable = measuredHeight > maxHeight

        let x = Self.clampedHorizontalOrigin(
            rawX: currentFrame.minX,
            panelWidth: currentFrame.width,
            screen: screen
        )
        let y = topY - height

        return NativeMenuPanelFrameResult(
            frame: NSRect(
                x: round(x),
                y: round(y),
                width: currentFrame.width,
                height: height
            ),
            isScrollable: isScrollable
        )
    }

    static func resolveAnchorRect(
        buttonRect: NSRect?,
        candidateStatusWindowFrames: [NSRect],
        mouseLocation: NSPoint,
        screens: [NativeMenuScreenGeometry],
        fallbackButtonWidth: CGFloat,
        fallbackButtonHeight: CGFloat,
        systemMenuBarThickness: CGFloat
    ) -> (anchorRect: NSRect, screen: NativeMenuScreenGeometry)? {
        guard !screens.isEmpty else {
            return nil
        }

        if let mouseScreen = screens.first(where: {
            Self.isPointInMenuBarBand(
                mouseLocation,
                on: $0,
                buttonHeight: fallbackButtonHeight,
                systemMenuBarThickness: systemMenuBarThickness
            )
        }) {
            if let buttonRect,
               Self.isValidStatusRect(buttonRect, on: mouseScreen),
               abs(buttonRect.midX - mouseLocation.x) <= max(buttonRect.width, 64)
            {
                return (buttonRect, mouseScreen)
            }

            let matchingCandidates = candidateStatusWindowFrames.filter {
                Self.isValidStatusRect($0, on: mouseScreen)
            }
            if let containing = matchingCandidates.first(where: {
                mouseLocation.x >= $0.minX - NativeMenuPanelMetrics.statusButtonHitTolerance
                    && mouseLocation.x <= $0.maxX + NativeMenuPanelMetrics.statusButtonHitTolerance
            }) {
                return (containing, mouseScreen)
            }
            if let nearest = matchingCandidates.min(by: {
                abs($0.midX - mouseLocation.x) < abs($1.midX - mouseLocation.x)
            }), abs(nearest.midX - mouseLocation.x) <= max(nearest.width, 64) {
                return (nearest, mouseScreen)
            }

            let width = max(fallbackButtonWidth, 24)
            let bottomY = Self.menuBarBottom(
                for: mouseScreen,
                buttonHeight: fallbackButtonHeight,
                systemThickness: systemMenuBarThickness
            )
            let syntheticRect = NSRect(
                x: mouseLocation.x - width / 2,
                y: bottomY,
                width: width,
                height: max(mouseScreen.frame.maxY - bottomY, NativeMenuPanelMetrics.fallbackMenuBarThickness)
            )
            return (syntheticRect, mouseScreen)
        }

        if let buttonRect,
           let buttonScreen = screens.first(where: { Self.isValidStatusRect(buttonRect, on: $0) })
        {
            return (buttonRect, buttonScreen)
        }

        for candidate in candidateStatusWindowFrames {
            if let candidateScreen = screens.first(where: { Self.isValidStatusRect(candidate, on: $0) }) {
                return (candidate, candidateScreen)
            }
        }

        let fallbackScreen = screens.first(where: { $0.frame.contains(mouseLocation) }) ?? screens[0]
        let bottomY = Self.menuBarBottom(
            for: fallbackScreen,
            buttonHeight: fallbackButtonHeight,
            systemThickness: systemMenuBarThickness
        )
        let width = max(fallbackButtonWidth, 24)
        let fallbackRect = NSRect(
            x: fallbackScreen.visibleFrame.maxX - width - NativeMenuPanelMetrics.screenEdgeMargin,
            y: bottomY,
            width: width,
            height: max(fallbackScreen.frame.maxY - bottomY, NativeMenuPanelMetrics.fallbackMenuBarThickness)
        )
        return (fallbackRect, fallbackScreen)
    }

    static func isPoint(_ point: NSPoint, insideStatusButtonRect rect: NSRect?) -> Bool {
        guard let rect, rect.width > 0, rect.height > 0 else {
            return false
        }
        return rect
            .insetBy(
                dx: -NativeMenuPanelMetrics.statusButtonHitTolerance,
                dy: -NativeMenuPanelMetrics.statusButtonHitTolerance
            )
            .contains(point)
    }

    private static func clampedHorizontalOrigin(
        rawX: CGFloat,
        panelWidth: CGFloat,
        screen: NativeMenuScreenGeometry
    ) -> CGFloat {
        let minX = screen.visibleFrame.minX + NativeMenuPanelMetrics.screenEdgeMargin
        let maxX = screen.visibleFrame.maxX - panelWidth - NativeMenuPanelMetrics.screenEdgeMargin
        if maxX < minX {
            return screen.visibleFrame.minX
        }
        return min(max(rawX, minX), maxX)
    }

    private static func isValidStatusRect(_ rect: NSRect, on screen: NativeMenuScreenGeometry) -> Bool {
        guard rect.width > 0, rect.height > 0 else {
            return false
        }
        guard screen.frame.intersects(rect) else {
            return false
        }
        return rect.minY >= screen.frame.minY && rect.maxY <= screen.frame.maxY + 2
    }

    private static func isPointInMenuBarBand(
        _ point: NSPoint,
        on screen: NativeMenuScreenGeometry,
        buttonHeight: CGFloat,
        systemMenuBarThickness: CGFloat
    ) -> Bool {
        guard screen.frame.contains(point) else {
            return false
        }
        let bandHeight = max(
            screen.frame.maxY - screen.visibleFrame.maxY,
            buttonHeight,
            systemMenuBarThickness,
            32
        ) + 20
        return point.y >= screen.frame.maxY - bandHeight
    }
}

@MainActor
final class NativeMenuFloatingPanel: NSPanel {
    var onRequestClose: (() -> Void)?

    init(rootView: NativeMenuPanelRootView) {
        let effectView = NSVisualEffectView(
            frame: NSRect(x: 0, y: 0, width: NativeMenuPanelMetrics.width, height: 100)
        )
        effectView.material = .menu
        effectView.blendingMode = .behindWindow
        effectView.state = .active
        effectView.wantsLayer = true
        effectView.layer?.cornerRadius = NativeMenuPanelMetrics.cornerRadius
        effectView.layer?.cornerCurve = .continuous
        effectView.layer?.masksToBounds = true

        super.init(
            contentRect: effectView.frame,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )

        self.level = .popUpMenu
        self.isFloatingPanel = true
        self.hidesOnDeactivate = false
        self.collectionBehavior = [
            .canJoinAllSpaces,
            .fullScreenAuxiliary,
            .transient,
            .ignoresCycle,
        ]
        self.isOpaque = false
        self.backgroundColor = .clear
        self.hasShadow = true
        self.isMovable = false
        self.isMovableByWindowBackground = false
        self.isReleasedWhenClosed = false
        self.animationBehavior = .none

        let hostingView = NativeMenuPanelHostingView(rootView: rootView)
        if #available(macOS 13.0, *) {
            hostingView.sizingOptions = []
        }
        hostingView.frame = effectView.bounds
        hostingView.autoresizingMask = [.width, .height]
        effectView.addSubview(hostingView)
        self.contentView = effectView
    }

    override var canBecomeKey: Bool {
        true
    }

    override var canBecomeMain: Bool {
        false
    }

    override func cancelOperation(_: Any?) {
        self.onRequestClose?()
    }

    override func keyDown(with event: NSEvent) {
        if event.keyCode == 53 {
            self.onRequestClose?()
            return
        }
        super.keyDown(with: event)
    }
}

private final class NativeMenuPanelHostingView<Content: View>: NSHostingView<Content> {
    override var allowsVibrancy: Bool {
        true
    }

    override func acceptsFirstMouse(for _: NSEvent?) -> Bool {
        true
    }
}
