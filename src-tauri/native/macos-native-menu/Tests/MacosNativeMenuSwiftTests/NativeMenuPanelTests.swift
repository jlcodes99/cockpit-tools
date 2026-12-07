import AppKit
import XCTest
@testable import MacosNativeMenuSwift

final class NativeMenuPanelTests: XCTestCase {
    private let primaryScreen = NativeMenuScreenGeometry(
        frame: NSRect(x: 0, y: 0, width: 2560, height: 1440),
        visibleFrame: NSRect(x: 0, y: 90, width: 2560, height: 1320)
    )

    private let primaryFullscreenScreen = NativeMenuScreenGeometry(
        frame: NSRect(x: 0, y: 0, width: 2560, height: 1440),
        visibleFrame: NSRect(x: 0, y: 0, width: 2560, height: 1440)
    )

    private let secondaryLeftScreen = NativeMenuScreenGeometry(
        frame: NSRect(x: -1920, y: 483, width: 1920, height: 1080),
        visibleFrame: NSRect(x: -1920, y: 483, width: 1920, height: 1050)
    )

    func testPanelFrameAnchorsBelowMenuBarInDesktopSpace() {
        let anchor = NSRect(x: 1830, y: 1410, width: 28, height: 30)
        let result = NativeMenuPanelLayout.panelFrame(
            anchorRect: anchor,
            contentHeight: 420,
            isRightToLeft: false,
            screen: self.primaryScreen,
            systemMenuBarThickness: 22
        )

        XCTAssertFalse(result.isScrollable)
        XCTAssertEqual(result.frame.minX, 1830)
        XCTAssertEqual(result.frame.maxY, 1410 - NativeMenuPanelMetrics.verticalGap)
        XCTAssertEqual(result.frame.width, NativeMenuPanelMetrics.width)
        XCTAssertEqual(result.frame.height, 420)
    }

    func testPanelFrameAnchorsBelowRevealedMenuBarInFullscreenSpace() {
        let anchor = NSRect(x: 1830, y: 1410, width: 28, height: 30)
        let result = NativeMenuPanelLayout.panelFrame(
            anchorRect: anchor,
            contentHeight: 420,
            isRightToLeft: false,
            screen: self.primaryFullscreenScreen,
            systemMenuBarThickness: 22
        )

        XCTAssertFalse(result.isScrollable)
        XCTAssertEqual(result.frame.maxY, 1410 - NativeMenuPanelMetrics.verticalGap)
        XCTAssertEqual(result.frame.height, 420)
    }

    func testPanelFrameClampsHorizontallyAtRightEdgeAndSupportsRTL() {
        let nearRightEdge = NSRect(x: 2490, y: 1410, width: 28, height: 30)
        let ltr = NativeMenuPanelLayout.panelFrame(
            anchorRect: nearRightEdge,
            contentHeight: 360,
            isRightToLeft: false,
            screen: self.primaryScreen,
            systemMenuBarThickness: 22
        )
        XCTAssertEqual(
            ltr.frame.maxX,
            self.primaryScreen.visibleFrame.maxX - NativeMenuPanelMetrics.screenEdgeMargin
        )

        let middleAnchor = NSRect(x: 1200, y: 1410, width: 28, height: 30)
        let rtl = NativeMenuPanelLayout.panelFrame(
            anchorRect: middleAnchor,
            contentHeight: 360,
            isRightToLeft: true,
            screen: self.primaryScreen,
            systemMenuBarThickness: 22
        )
        XCTAssertEqual(rtl.frame.maxX, middleAnchor.maxX)
    }

    func testPanelFrameClampsHeightAndEnablesScrollingWhenContentExceedsScreen() {
        let shortScreen = NativeMenuScreenGeometry(
            frame: NSRect(x: 0, y: 0, width: 1280, height: 500),
            visibleFrame: NSRect(x: 0, y: 40, width: 1280, height: 430)
        )
        let anchor = NSRect(x: 900, y: 470, width: 28, height: 30)
        let result = NativeMenuPanelLayout.panelFrame(
            anchorRect: anchor,
            contentHeight: 900,
            isRightToLeft: false,
            screen: shortScreen,
            systemMenuBarThickness: 22
        )

        XCTAssertTrue(result.isScrollable)
        XCTAssertEqual(result.frame.maxY, 470 - NativeMenuPanelMetrics.verticalGap)
        XCTAssertGreaterThanOrEqual(
            result.frame.minY,
            shortScreen.visibleFrame.minY + NativeMenuPanelMetrics.screenEdgeMargin
        )
    }

    func testResizedFrameKeepsTopEdgePinnedWhileHeightChanges() {
        let initial = NSRect(x: 1830, y: 986, width: NativeMenuPanelMetrics.width, height: 420)
        let grown = NativeMenuPanelLayout.resizedFrame(
            currentFrame: initial,
            contentHeight: 510,
            screen: self.primaryScreen
        )
        XCTAssertEqual(grown.frame.maxY, initial.maxY)
        XCTAssertEqual(grown.frame.minX, initial.minX)
        XCTAssertEqual(grown.frame.height, 510)
        XCTAssertFalse(grown.isScrollable)

        let shrunk = NativeMenuPanelLayout.resizedFrame(
            currentFrame: grown.frame,
            contentHeight: 320,
            screen: self.primaryScreen
        )
        XCTAssertEqual(shrunk.frame.maxY, initial.maxY)
        XCTAssertEqual(shrunk.frame.height, 320)
    }

    func testResolveAnchorRectFollowsClickedSecondaryMonitorAndIgnoresOffscreenVariants() {
        let primaryButtonRect = NSRect(x: 1830, y: 1410, width: 28, height: 30)
        let offscreenVariant = NSRect(x: 0, y: -30, width: 16, height: 30)
        let unpositionedSecondaryVariant = NSRect(x: -1920, y: 1533, width: 16, height: 30)
        let mouseOnSecondaryMenuBar = NSPoint(x: -720, y: 1548)

        let resolved = NativeMenuPanelLayout.resolveAnchorRect(
            buttonRect: primaryButtonRect,
            candidateStatusWindowFrames: [offscreenVariant, unpositionedSecondaryVariant],
            mouseLocation: mouseOnSecondaryMenuBar,
            screens: [self.primaryScreen, self.secondaryLeftScreen],
            fallbackButtonWidth: 28,
            fallbackButtonHeight: 30,
            systemMenuBarThickness: 22
        )

        XCTAssertNotNil(resolved)
        XCTAssertEqual(resolved?.screen, self.secondaryLeftScreen)
        XCTAssertEqual(resolved?.anchorRect.minY, 1533)
        XCTAssertEqual(resolved?.anchorRect.midX ?? 0, -720, accuracy: 0.5)
    }

    func testResolveAnchorRectFallsBackToButtonRectWhenCursorIsOutsideMenuBar() {
        let primaryButtonRect = NSRect(x: 1830, y: 1410, width: 28, height: 30)
        let mouseInMiddleOfScreen = NSPoint(x: 400, y: 300)

        let resolved = NativeMenuPanelLayout.resolveAnchorRect(
            buttonRect: primaryButtonRect,
            candidateStatusWindowFrames: [],
            mouseLocation: mouseInMiddleOfScreen,
            screens: [self.primaryScreen, self.secondaryLeftScreen],
            fallbackButtonWidth: 28,
            fallbackButtonHeight: 30,
            systemMenuBarThickness: 22
        )

        XCTAssertEqual(resolved?.screen, self.primaryScreen)
        XCTAssertEqual(resolved?.anchorRect, primaryButtonRect)
    }

    func testStatusItemDismissalSuppressesImmediateDuplicateToggleOnce() async {
        await MainActor.run {
            let controller = NativeMenuPopoverController()
            let t0 = Date(timeIntervalSince1970: 1_000)

            XCTAssertFalse(controller.consumeToggleSuppressionIfActive(at: t0))
            controller.markStatusItemDismissal(at: t0)
            XCTAssertTrue(controller.consumeToggleSuppressionIfActive(at: t0.addingTimeInterval(0.05)))
            // Suppression is consumed on first toggle so a subsequent click can reopen immediately.
            XCTAssertFalse(controller.consumeToggleSuppressionIfActive(at: t0.addingTimeInterval(0.06)))

            controller.markStatusItemDismissal(at: t0)
            XCTAssertFalse(controller.consumeToggleSuppressionIfActive(at: t0.addingTimeInterval(0.5)))
        }
    }
}
