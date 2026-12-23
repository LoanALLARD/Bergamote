import AppKit
import BergamoteKit
import ImageIO
import SwiftUI
import Testing
import UniformTypeIdentifiers
@testable import Bergamote

/// Rend le camembert et le panneau de la barre des menus dans des fenêtres hors écran, et les
/// enregistre en PNG (images du README).
///
///     BERGAMOTE_SNAPSHOT_DIR=build/snapshots swift test --filter Snapshot
///
/// Rien ne s'affiche à l'écran : les fenêtres ne sont jamais mises au premier plan.
@MainActor
@Suite("Rendu de l'interface", .serialized, .enabled(if: ProcessInfo.processInfo.environment["BERGAMOTE_SNAPSHOT_DIR"] != nil))
struct SnapshotTests {
    let output = URL(fileURLWithPath: ProcessInfo.processInfo.environment["BERGAMOTE_SNAPSHOT_DIR"] ?? NSTemporaryDirectory() + "bergamote-snapshots")

    @Test func renderWheelsAndMenuBarPanel() async throws {
        try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
        let files = try sampleFiles()
        let images = files.filter { $0.pathExtension == "png" }
        let pdfs = files.filter { $0.pathExtension == "pdf" }
        let size = CGSize(width: RadialMenuView.size, height: RadialMenuView.size)

        let conversion = RadialMenuModel()
        let imageActions = FileActionCatalog.actions(for: .conversion, inputs: images.map { _ in .png })
        conversion.configure(kind: .conversion, files: images, actions: imageActions)
        conversion.highlighted = 1
        try await snapshot(RadialMenuView(model: conversion) { _, _, _ in }, size: size, name: "wheel-convert", borderless: true)

        let tools = RadialMenuModel()
        tools.configure(kind: .tools, files: pdfs, actions: FileActionCatalog.actions(for: .tools, inputs: pdfs.map { _ in .pdf }))
        tools.highlighted = 2
        try await snapshot(RadialMenuView(model: tools) { _, _, _ in }, size: size, name: "wheel-tools", borderless: true)

        tools.highlighted = nil
        tools.status = .done(FileConverter.summary(ofCreated: pdfs.count))
        try await snapshot(RadialMenuView(model: tools) { _, _, _ in }, size: size, name: "wheel-done", borderless: true)

        // Sous-anneau : « Compresser » survolée, puis un de ses niveaux visé.
        let retouch = RadialMenuModel()
        let retouchActions = FileActionCatalog.actions(for: .tools, inputs: images.map { _ in .png })
        let compress = try #require(retouchActions.firstIndex { $0.operation == .compress })
        retouch.configure(kind: .tools, files: images, actions: retouchActions)
        retouch.highlighted = compress
        try await snapshot(RadialMenuView(model: retouch) { _, _, _ in }, size: size, name: "wheel-options-default", borderless: true)
        retouch.highlightedOption = 2
        try await snapshot(RadialMenuView(model: retouch) { _, _, _ in }, size: size, name: "wheel-options", borderless: true)

        // Le choix touché par un point correspond bien à celui dessiné ; hors de l'arc, rien.
        let options = retouchActions[compress].options.count
        for option in 0..<options {
            let offset = RadialMenuView.optionOffset(parent: compress, count: retouchActions.count, option: option, options: options)
            let point = CGPoint(x: RadialMenuView.size / 2 + offset.width, y: RadialMenuView.size / 2 + offset.height)
            retouch.highlightedOption = nil
            #expect(RadialMenuView.hit(at: point, in: retouch) == WheelGeometry.Hit(slice: compress, option: option))
            retouch.highlighted = nil
            #expect(RadialMenuView.hit(at: point, in: retouch) == WheelGeometry.Hit())
            retouch.highlighted = compress
        }

        tools.lastResult = FileConverter.summary(ofCreated: 1)
        // Fond explicite : dans la barre des menus, macOS le fournit ; dans une capture, il serait transparent.
        let panel = MenuBarPanel(model: tools, updates: Self.updates()).background(Color(nsColor: .windowBackgroundColor))
        try await snapshot(panel, size: CGSize(width: 320, height: 250), name: "menu-bar-panel", borderless: true)
        let offered = MenuBarPanel(model: tools, updates: Self.updates(offering: "0.2.0")).background(Color(nsColor: .windowBackgroundColor))
        try await snapshot(offered, size: CGSize(width: 320, height: 290), name: "menu-bar-panel-update", borderless: true)

        // La part touchée par un point correspond bien à celle dessinée.
        let center = RadialMenuView.size / 2
        let radius = (RadialMenuView.innerRadius + RadialMenuView.outerRadius) / 2
        for index in imageActions.indices {
            let offset = RadialMenuView.labelOffset(index: index, count: imageActions.count)
            let point = CGPoint(x: center + offset.width * radius / (radius + 4), y: center + offset.height * radius / (radius + 4))
            #expect(RadialMenuView.slice(at: point, count: imageActions.count) == index)
        }
    }

    /// La compression d'une vidéo : la roue à une seule part, puis la fenêtre d'avancement.
    @Test func renderVideoCompression() async throws {
        try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
        let video = URL(fileURLWithPath: "/tmp/vacances-en-bretagne.mov")
        let wheel = RadialMenuModel()
        wheel.configure(kind: .tools, files: [video], actions: FileActionCatalog.actions(for: .tools, inputs: [.quickTimeMovie]))
        wheel.highlighted = 0
        wheel.highlightedOption = 2
        let size = CGSize(width: RadialMenuView.size, height: RadialMenuView.size)
        try await snapshot(RadialMenuView(model: wheel) { _, _, _ in }, size: size, name: "wheel-video", borderless: true)

        let small = CGSize(width: CompressionView.width, height: 104)
        let view = { (model: CompressionModel) in
            CompressionView(model: model, cancel: {}, close: {}).background(Color(nsColor: .windowBackgroundColor))
        }
        let running = CompressionModel(files: [video])
        #expect(running.detail == L("progress.preparing"))
        running.update(CompressionProgress(index: 0, fraction: 0.42), elapsed: 60)
        #expect(running.detail.contains("42") && running.detail.contains("2 min"))
        try await snapshot(view(running), size: small, name: "compression-running", borderless: true)
        let several = CompressionModel(files: [video, video, video])
        several.update(CompressionProgress(index: 1, fraction: 0.5), elapsed: 10)
        // Un rapport en retard ne fait pas reculer la barre.
        several.update(CompressionProgress(index: 0, fraction: 0.3), elapsed: 11)
        #expect(several.progress.index == 1 && several.step == "Fichier 2 sur 3")
        try await snapshot(view(several), size: small, name: "compression-several", borderless: true)
        running.status = .done(FileConverter.summary(ofCreated: 1), "184 Mo → 41,3 Mo")
        try await snapshot(view(running), size: small, name: "compression-done", borderless: true)
        several.status = .failed("macOS ne sait pas lire la vidéo « vacances-en-bretagne.mov »")
        try await snapshot(view(several), size: small, name: "compression-failed", borderless: true)
    }

    /// L'écran « Redimensionner » : à l'ouverture, puis avec un cadre carré et une taille saisie.
    @Test func renderResizeEditor() async throws {
        try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
        let photo = try #require(Self.landscape(width: 1600, height: 1000))
        let model = ResizeEditorModel(files: [URL(fileURLWithPath: "/tmp/vacances.jpg")], preview: photo, imageSize: (4000, 2500))
        let view = { ResizeEditorView(model: model, cancel: {}, create: {}).background(Color(nsColor: .windowBackgroundColor)) }
        let size = CGSize(width: ResizeEditorView.width, height: 560)
        try await snapshot(view(), size: size, name: "resize-editor-open", borderless: true)
        #expect(model.plan.width == 4000 && model.plan.height == 2500 && !model.plan.changes)

        model.select(ratio: [1, 1])
        #expect(model.plan.crop == CGRect(x: 750, y: 0, width: 2500, height: 2500))
        // Le coin en bas à droite tiré vers l'intérieur, puis le cadre glissé vers la gauche.
        model.drag(.bottomRight, by: CGSize(width: -0.2, height: 0), from: model.edit.frame)
        model.drag(.move, by: CGSize(width: -0.1, height: 0.1), from: model.edit.frame)
        #expect(model.plan.crop == CGRect(x: 350, y: 250, width: 1700, height: 1700))
        model.setSize(.width, to: 1080)
        #expect(model.plan.width == 1080 && model.plan.height == 1080 && model.plan.suffix == " (1080x1080)")
        try await snapshot(view(), size: size, name: "resize-editor", borderless: true)

        // Le cadre dessiné tombe bien sous le pointeur : son coin s'attrape là où il est affiché.
        let area = FramePreview.imageRect(in: ResizeEditorView.previewSize, image: model.imageSize)
        let drawn = FramePreview.frameRect(model.edit.frame, in: area)
        let corner = CGPoint(x: (drawn.maxX + 4 - area.minX) / area.width, y: (drawn.maxY - 4 - area.minY) / area.height)
        let tolerance = CGSize(width: FramePreview.grip / area.width, height: FramePreview.grip / area.height)
        #expect(ImageEdit.handle(at: corner, frame: model.edit.frame, tolerance: tolerance) == .bottomRight)

        // Plusieurs images, résultat affiché.
        model.reset()
        #expect(model.edit == ImageEdit())
        let batch = ResizeEditorModel(
            files: (1...3).map { URL(fileURLWithPath: "/tmp/photo-\($0).jpg") }, preview: photo, imageSize: (4000, 2500))
        batch.setSize(.height, to: 1200)
        batch.status = .done(FileConverter.summary(ofCreated: 3))
        let done = ResizeEditorView(model: batch, cancel: {}, create: {}).background(Color(nsColor: .windowBackgroundColor))
        try await snapshot(done, size: size, name: "resize-editor-done", borderless: true)
        #expect(batch.title == L("editor.title_many", ["count": "3"]))
    }

    /// Un paysage simple (ciel, soleil, collines) pour l'aperçu de l'écran « Redimensionner ».
    private static func landscape(width: Int, height: Int) -> CGImage? {
        guard let context = CGContext(
            data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
        else { return nil }
        let (w, h) = (CGFloat(width), CGFloat(height))
        let sky = CGGradient(
            colorsSpace: CGColorSpaceCreateDeviceRGB(),
            colors: [CGColor(red: 0.98, green: 0.80, blue: 0.55, alpha: 1), CGColor(red: 0.35, green: 0.60, blue: 0.90, alpha: 1)] as CFArray,
            locations: [0, 1])!
        context.drawLinearGradient(sky, start: CGPoint(x: 0, y: h * 0.3), end: CGPoint(x: 0, y: h), options: [.drawsBeforeStartLocation])
        context.setFillColor(CGColor(red: 1, green: 0.93, blue: 0.6, alpha: 1))
        context.fillEllipse(in: CGRect(x: w * 0.62, y: h * 0.55, width: h * 0.22, height: h * 0.22))
        for (color, base, peak) in [
            (CGColor(red: 0.30, green: 0.52, blue: 0.36, alpha: 1), 0.42, 0.16),
            (CGColor(red: 0.18, green: 0.38, blue: 0.27, alpha: 1), 0.28, 0.12),
        ] {
            context.setFillColor(color)
            context.move(to: CGPoint(x: 0, y: 0))
            context.addLine(to: CGPoint(x: 0, y: h * base))
            context.addCurve(
                to: CGPoint(x: w, y: h * base), control1: CGPoint(x: w * 0.3, y: h * (base + peak * 2)),
                control2: CGPoint(x: w * 0.7, y: h * (base - peak)))
            context.addLine(to: CGPoint(x: w, y: 0))
            context.closePath()
            context.fillPath()
        }
        return context.makeImage()
    }

    /// Les réglages, le panneau et un camembert dans chaque langue : `settings-fr.png`, `settings-en.png`…
    @Test func renderEachLanguage() async throws {
        try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
        defer { Localization.apply(preference: "fr") }
        let files = try sampleFiles()
        let (images, pdfs) = (files.filter { $0.pathExtension == "png" }, files.filter { $0.pathExtension == "pdf" })
        for language in Localization.languages.map(\.code) {
            Localization.apply(preference: language)
            #expect(Localization.current == language)
            for (updates, name) in [(Self.updates(), "settings-\(language)"), (Self.updates(offering: "0.2.0"), "settings-update-\(language)")] {
                let settings = SettingsView(updates: updates).environment(FolderAccessStore()).background(Color(nsColor: .windowBackgroundColor))
                try await snapshot(settings, size: CGSize(width: 480, height: 760), name: name, borderless: true)
            }

            let size = CGSize(width: RadialMenuView.size, height: RadialMenuView.size)
            let conversion = RadialMenuModel()
            conversion.configure(kind: .conversion, files: images, actions: FileActionCatalog.actions(for: .conversion, inputs: images.map { _ in .png }))
            conversion.highlighted = 1
            try await snapshot(RadialMenuView(model: conversion) { _, _, _ in }, size: size, name: "wheel-convert-\(language)", borderless: true)

            let tools = RadialMenuModel()
            tools.configure(kind: .tools, files: pdfs, actions: FileActionCatalog.actions(for: .tools, inputs: pdfs.map { _ in .pdf }))
            tools.highlighted = 2
            tools.lastResult = FileConverter.summary(ofCreated: 1)
            try await snapshot(RadialMenuView(model: tools) { _, _, _ in }, size: size, name: "wheel-tools-\(language)", borderless: true)
            let panel = MenuBarPanel(model: tools, updates: Self.updates()).background(Color(nsColor: .windowBackgroundColor))
            try await snapshot(panel, size: CGSize(width: 320, height: 250), name: "menu-bar-panel-\(language)", borderless: true)
        }
    }

    /// L'icône de la barre des menus, agrandie huit fois sur fond clair : `menu-bar-icon.png`.
    @Test func renderMenuBarIcon() throws {
        try FileManager.default.createDirectory(at: output, withIntermediateDirectories: true)
        let side = 144
        let bitmap = try #require(NSBitmapImageRep(
            bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side, bitsPerSample: 8, samplesPerPixel: 4,
            hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
        NSColor.white.setFill()
        NSRect(x: 0, y: 0, width: side, height: side).fill()
        BrandMark.menuBarImage.draw(in: NSRect(x: 0, y: 0, width: side, height: side))
        NSGraphicsContext.restoreGraphicsState()
        try #require(bitmap.representation(using: .png, properties: [:])).write(to: output.appendingPathComponent("menu-bar-icon.png"))
        // Le fût et les deux panses sont bien dessinés : du noir à gauche et à droite, du blanc dans un coin.
        #expect(bitmap.colorAt(x: 48, y: 72)?.brightnessComponent ?? 1 < 0.2)
        #expect(bitmap.colorAt(x: 90, y: 100)?.brightnessComponent ?? 1 < 0.2)
        #expect(bitmap.colorAt(x: 4, y: 4)?.brightnessComponent ?? 0 > 0.9)
    }

    /// Une vérification déjà faite, sans réseau : à jour, ou avec une version à proposer.
    private static func updates(offering version: String? = nil) -> UpdateChecker {
        let defaults = MemoryDefaults()
        defaults.set(version, forKey: UpdateChecker.versionKey)
        defaults.set(UpdateCheckerTests.page, forKey: UpdateChecker.urlKey)
        return UpdateChecker(defaults: defaults, currentVersion: "0.1.0") { .unreachable }
    }

    /// Trois PNG et quatre PDF d'une page, pour des résumés réalistes au centre du camembert.
    private func sampleFiles() throws -> [URL] {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("bergamote-snapshot-files-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var files: [URL] = []
        for index in 1...3 {
            let url = folder.appendingPathComponent("photo-\(index).png")
            let context = CGContext(
                data: nil, width: 400, height: 300, bitsPerComponent: 8, bytesPerRow: 0,
                space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)!
            context.setFillColor(CGColor(red: 0.9, green: 0.5, blue: 0.2, alpha: 1))
            context.fill(CGRect(x: 0, y: 0, width: 400, height: 300))
            let destination = try #require(CGImageDestinationCreateWithURL(url as CFURL, UTType.png.identifier as CFString, 1, nil))
            CGImageDestinationAddImage(destination, context.makeImage()!, nil)
            #expect(CGImageDestinationFinalize(destination))
            files.append(url)
        }
        for index in 1...4 {
            let url = folder.appendingPathComponent("document-\(index).pdf")
            var box = CGRect(x: 0, y: 0, width: 595, height: 842)
            let context = try #require(CGContext(url as CFURL, mediaBox: &box, nil))
            context.beginPDFPage(nil)
            context.endPDFPage()
            context.closePDF()
            files.append(url)
        }
        return files
    }

    private func snapshot(_ view: some View, size: CGSize, name: String, borderless: Bool = false) async throws {
        _ = NSApplication.shared
        let window = NSWindow(
            contentRect: CGRect(origin: .zero, size: size),
            styleMask: borderless ? [.borderless] : [.titled, .closable, .fullSizeContentView],
            backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        if borderless {
            window.backgroundColor = .clear
            window.isOpaque = false
        }
        let hosting = NSHostingView(rootView: view)
        window.contentView = hosting
        window.setContentSize(size)

        // Laisse SwiftUI exécuter les .task et dessiner.
        for _ in 0..<20 {
            hosting.layoutSubtreeIfNeeded()
            try await Task.sleep(for: .milliseconds(50))
        }

        let frameView = hosting.superview ?? hosting
        let bounds = frameView.bounds
        let representation = try #require(frameView.bitmapImageRepForCachingDisplay(in: bounds))
        frameView.cacheDisplay(in: bounds, to: representation)
        let png = try #require(representation.representation(using: .png, properties: [:]))
        try png.write(to: output.appendingPathComponent("\(name).png"))
        window.close()
    }
}
