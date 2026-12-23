import AppKit
import BergamoteKit
import os
import SwiftUI
import UniformTypeIdentifiers

/// Fait apparaître le camembert : on glisse des fichiers depuis n'importe quelle
/// app, on tape ⇧ (convertir) ou ⌘ (outils), et le camembert s'ouvre sous le curseur.
///
/// - Détection : relevé permanent à 20 Hz de l'état global (bouton, presse-papiers de glisser,
///   touches de modification), doublé de moniteurs d'événements pour réagir plus vite. Le relevé ne
///   dépend pas des événements livrés pendant un glisser du Finder. La décision est prise par
///   `WheelTriggerDetector`.
/// - App Nap désactivé pendant la surveillance : sinon la minuterie est ralentie dès que l'app
///   passe en arrière-plan.
/// - Fichiers : aperçu lu dans le presse-papiers de glisser-déposer ; l'accès réel vient du dépôt.
/// - Diagnostic : `open Bergamote.app --args -wheel.debug YES` journalise chaque transition.
@MainActor
final class RadialMenuController {
    static let enabledKey = "wheel.enabled"
    static let conversionModifierKey = "wheel.conversion.modifier"
    static let toolsModifierKey = "wheel.tools.modifier"
    static let soundKey = "wheel.sound"
    static let debugKey = "wheel.debug"

    /// Diagnostic sur la sortie d'erreur quand BERGAMOTE_DEBUG est défini : sert au test de bout
    /// en bout (mac/scripts/smoke-test.swift).
    private static let tracesToStandardError = ProcessInfo.processInfo.environment["BERGAMOTE_DEBUG"] != nil
    static func debug(_ message: @autoclosure () -> String) {
        if tracesToStandardError { FileHandle.standardError.write(Data("bergamote: \(message())\n".utf8)) }
    }

    let model = RadialMenuModel()
    private let folderAccess: FolderAccessStore
    private let resizeEditor = ResizeEditorController()
    private let compressions = CompressionController()
    private var detector = WheelTriggerDetector()
    private var panel: NSPanel?
    private var monitors: [Any] = []
    private var pollTimer: Timer?
    private var activity: NSObjectProtocol?
    private var trace = Trace()

    init(folderAccess: FolderAccessStore) {
        self.folderAccess = folderAccess
    }

    // MARK: Surveillance du geste

    func startMonitoring() {
        guard pollTimer == nil else { return }
        activity = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiatedAllowingIdleSystemSleep, .latencyCritical],
            reason: "Surveillance du geste du camembert")

        let mask: NSEvent.EventTypeMask = [.leftMouseDown, .leftMouseDragged, .leftMouseUp, .flagsChanged]
        if let global = NSEvent.addGlobalMonitorForEvents(matching: mask, handler: { [weak self] _ in
            MainActor.assumeIsolated { self?.sample() }
        }) {
            monitors.append(global)
        }
        if let local = NSEvent.addLocalMonitorForEvents(matching: mask, handler: { [weak self] event in
            MainActor.assumeIsolated { self?.sample() }
            return event
        }) {
            monitors.append(local)
        }

        let timer = Timer(timeInterval: 1.0 / 20, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.sample() }
        }
        timer.tolerance = 0.01
        // Mode « common » : la minuterie tourne aussi pendant un glisser lancé depuis Bergamote.
        RunLoop.main.add(timer, forMode: .common)
        pollTimer = timer
        Logger.wheel.notice("Camembert : surveillance active, \(self.monitors.count, privacy: .public) moniteur(s), App Nap désactivé")
        Self.debug("started; language \(Localization.current)")

        // Diagnostic : `--args -wheel.demo conversion` ouvre le camembert du glisser en cours au bout de
        // 2 s, comme si la touche avait été tapée, puis le referme. Sert à vérifier l'affichage seul.
        if let demo = UserDefaults.standard.string(forKey: "wheel.demo").flatMap(WheelKind.init(rawValue:)) {
            Task {
                try? await Task.sleep(for: .seconds(2))
                presentForDrag(demo)
                try? await Task.sleep(for: .seconds(4))
                hidePanel()
            }
        }
    }

    private func sample() {
        guard UserDefaults.standard.object(forKey: Self.enabledKey) as? Bool ?? true else { return }
        detector.bindings = Self.bindings()
        let sample = WheelTriggerDetector.Sample(
            isMouseDown: NSEvent.pressedMouseButtons & 1 != 0,
            dragPasteboardChangeCount: NSPasteboard(name: .drag).changeCount,
            modifiers: WheelModifier(NSEvent.modifierFlags))
        let decision = detector.update(sample)
        if UserDefaults.standard.bool(forKey: Self.debugKey) { trace.record(sample, decision) }
        switch decision {
        case .show(let kind): presentForDrag(kind)
        case .hide: dismissAfterDrag()
        case .none: break
        }
    }

    static func bindings() -> [WheelModifier: WheelKind] {
        let defaults = UserDefaults.standard
        let conversion = WheelModifier(rawValue: defaults.object(forKey: conversionModifierKey) as? Int ?? WheelModifier.shift.rawValue)
        let tools = WheelModifier(rawValue: defaults.object(forKey: toolsModifierKey) as? Int ?? WheelModifier.command.rawValue)
        var bindings = [tools: WheelKind.tools]
        bindings[conversion] = .conversion  // en cas de conflit, la conversion l'emporte
        return bindings
    }

    // MARK: Affichage

    /// Fichiers du glisser en cours. `readObjects` résout en principe les références de fichier du
    /// Finder (`file:///.file/id=…`) ; `filePathURL` garantit un chemin, donc une extension, dans tous les cas.
    static func draggedFiles() -> [URL] {
        let pasteboard = NSPasteboard(name: .drag)
        let urls = pasteboard.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        return urls.map { ($0 as NSURL).filePathURL ?? $0 }
    }

    private func presentForDrag(_ kind: WheelKind) {
        let urls = Self.draggedFiles()
        let types = urls.compactMap(FileTypes.contentType)
        var actions = FileActionCatalog.actions(for: kind, inputs: types)
        // Des fichiers sont glissés mais leur type reste illisible avant le dépôt : on propose les
        // actions courantes, vérifiées au dépôt, quand la sandbox donne accès aux fichiers.
        if actions.isEmpty, !urls.isEmpty, types.count < urls.count {
            actions = FileActionCatalog.commonActions(for: kind)
        }
        Logger.wheel.notice("""
            Camembert \(kind.rawValue, privacy: .public) demandé : \(urls.count, privacy: .public) fichier(s), \
            \(types.count, privacy: .public) typé(s) [\(Set(types.compactMap(\.preferredFilenameExtension)).sorted().joined(separator: ","), privacy: .public)], \
            \(actions.count, privacy: .public) action(s)
            """)
        Self.debug("gesture: \(kind.rawValue); files: \(urls.count); slices: \(actions.map(\.title).joined(separator: ", "))")
        guard !actions.isEmpty else {
            detector.dismiss()
            hidePanel()
            return
        }
        model.configure(kind: kind, files: urls, actions: actions)
        showPanel(at: NSEvent.mouseLocation)
    }

    private func dismissAfterDrag() {
        // Le dépôt (performDrop) arrive au même moment que le relâchement du bouton : on laisse
        // un instant à l'action pour démarrer, sinon on ferme.
        Task {
            try? await Task.sleep(for: .milliseconds(250))
            if model.status == .idle { hidePanel() }
        }
    }

    private func showPanel(at location: NSPoint) {
        let panel = self.panel ?? makePanel()
        self.panel = panel
        let size = RadialMenuView.size
        var origin = NSPoint(x: location.x - size / 2, y: location.y - size / 2)
        if let screen = NSScreen.screens.first(where: { $0.frame.contains(location) }) {
            origin.x = min(max(origin.x, screen.visibleFrame.minX), screen.visibleFrame.maxX - size)
            origin.y = min(max(origin.y, screen.visibleFrame.minY), screen.visibleFrame.maxY - size)
        }
        panel.setFrameOrigin(origin)
        panel.orderFrontRegardless()
    }

    private func makePanel() -> NSPanel {
        let size = RadialMenuView.size
        let panel = NSPanel(
            contentRect: NSRect(x: 0, y: 0, width: size, height: size),
            styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: true)
        panel.isFloatingPanel = true
        panel.level = .popUpMenu
        panel.backgroundColor = .clear
        panel.isOpaque = false
        panel.hasShadow = false
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient, .ignoresCycle]
        panel.contentView = NSHostingView(rootView: RadialMenuView(model: model) { [weak self] action, choice, urls in
            self?.run(action, choice: choice, on: urls)
        })
        return panel
    }

    private func hidePanel() {
        panel?.orderOut(nil)
        detector.dismiss()
        model.configure(kind: model.kind, files: [], actions: [])
    }

    // MARK: Action

    private func run(_ action: FileAction, choice: ActionChoice?, on urls: [URL]) {
        guard model.status == .idle, !urls.isEmpty else { return }
        // Après un camembert « actions courantes », on vérifie maintenant que les fichiers déposés
        // (désormais accessibles) se prêtent à l'action choisie.
        let types = urls.map { FileTypes.contentType(of: $0) ?? .data }
        guard FileActionCatalog.actions(for: model.kind, inputs: types).contains(where: { $0.operation == action.operation }) else {
            finish(with: .failed(L("error.not_applicable", ["title": action.title])))
            return
        }

        // Le résultat va à côté de l'original : il faut le droit d'écrire dans son dossier.
        let folders = Set(urls.map { $0.deletingLastPathComponent() })
        let opensEditor = action.operation == .resize
        let compressesVideo = action.operation == .compress && types.contains { FileCategory($0) == .video }
        if !folderAccess.covers(folders) {
            // Première fois : le camembert s'efface le temps de la demande d'autorisation.
            let center = panel.map { NSPoint(x: $0.frame.midX, y: $0.frame.midY) } ?? NSEvent.mouseLocation
            panel?.orderOut(nil)
            guard folderAccess.requestAccess(covering: folders) else {
                Logger.wheel.notice("Camembert : accès au dossier refusé, rien n'a été enregistré")
                NSSound.beep()
                hidePanel()
                return
            }
            if !opensEditor && !compressesVideo { showPanel(at: center) }
        }

        // « Redimensionner » n'a pas de réglage tout fait : le camembert laisse la place à un
        // écran où l'on recadre et choisit la taille.
        if opensEditor {
            let opened = resizeEditor.open(files: urls) { [weak self] edit, plan in
                guard let self else { return .idle }
                let status = await self.convert(action, edit: edit, detail: "\(plan.width)x\(plan.height)", on: urls)
                self.record(status)
                return status
            }
            guard opened else {
                finish(with: .failed(L("error.unreadable", ["name": urls[0].lastPathComponent])))
                return
            }
            Self.debug("editor: \(action.title) for \(urls.count) file(s)")
            hidePanel()
            return
        }

        // Une vidéo prend du temps : le camembert laisse la place à une petite fenêtre d'avancement.
        if compressesVideo {
            compress(action, choice: choice, on: urls)
            hidePanel()
            return
        }

        model.status = .working(action.title)
        Task { finish(with: await convert(action, choice: choice, detail: choice?.id, on: urls)) }
    }

    /// Exécute l'action hors du fil principal et renvoie ce qu'il faut afficher. Pas d'ouverture
    /// du Finder : le fichier apparaît simplement à côté de l'original.
    private func convert(
        _ action: FileAction, choice: ActionChoice? = nil, edit: ImageEdit? = nil, detail: String?, on urls: [URL]
    ) async -> RadialMenuModel.Status {
        Self.debug("action: \(action.title)\(detail.map { " [\($0)]" } ?? "") on \(urls.count) file(s)")
        let scopes = folderAccess.startAccessing()
        defer { scopes.forEach { $0.stopAccessingSecurityScopedResource() } }
        let started = Date()
        let result = await Task.detached(priority: .userInitiated) {
            Result { try FileConverter().perform(action.operation, choice: choice, edit: edit, on: urls) }
        }.value
        switch result {
        case .success(let produced):
            Logger.wheel.notice("""
                Camembert : \(action.title, privacy: .public) \(detail ?? "", privacy: .public) sur \(urls.count, privacy: .public) fichier(s) → \
                \(produced.count, privacy: .public) créé(s) en \(Int(Date().timeIntervalSince(started) * 1000), privacy: .public) ms
                """)
            return .done(FileConverter.summary(ofCreated: produced.count))
        case .failure(let error):
            Logger.wheel.error("Camembert : échec de \(action.title, privacy: .public) : \(error.localizedDescription, privacy: .public)")
            return .failed(error.localizedDescription)
        }
    }

    private func compress(_ action: FileAction, choice: ActionChoice?, on urls: [URL]) {
        Self.debug("action: \(action.title)\(choice.map { " [\($0.id)]" } ?? "") on \(urls.count) file(s)")
        let scopes = folderAccess.startAccessing()
        compressions.start(files: urls) { progress in
            try await FileConverter().compress(urls, choice: choice, progress: progress)
        } finished: { [weak self] status in
            scopes.forEach { $0.stopAccessingSecurityScopedResource() }
            Logger.wheel.notice("Camembert : \(action.title, privacy: .public) \(choice?.id ?? "", privacy: .public) sur \(urls.count, privacy: .public) vidéo(s) → \(String(describing: status), privacy: .public)")
            switch status {
            case .done(let message, let saving): self?.record(.done([message, saving].compactMap(\.self).joined(separator: " · ")))
            case .failed(let message): self?.record(.failed(message))
            case .running, .cancelled: Self.debug("result: cancelled")
            }
        }
    }

    /// Garde le résultat pour le panneau de la barre des menus.
    private func record(_ status: RadialMenuModel.Status) {
        Self.debug("result: \(status)")
        if case .done(let message) = status { model.lastResult = message }
        if case .failed(let message) = status { model.lastResult = message }
    }

    /// Affiche le résultat au centre du camembert, le garde pour le panneau de la barre des
    /// menus, puis referme.
    private func finish(with status: RadialMenuModel.Status) {
        record(status)
        model.status = status
        Task {
            try? await Task.sleep(for: .seconds(1.2))
            hidePanel()
        }
    }
}

/// Journal de diagnostic (`-wheel.debug YES`) : chaque transition d'état, et toutes les 5 s le
/// rythme réel des relevés, pour voir si App Nap ou la sandbox bloquent la détection.
@MainActor
private struct Trace {
    private var last: WheelTriggerDetector.Sample?
    private var samples = 0
    private var windowStart = Date()

    mutating func record(_ sample: WheelTriggerDetector.Sample, _ decision: WheelTriggerDetector.Decision) {
        samples += 1
        let changed = last.map {
            $0.isMouseDown != sample.isMouseDown || $0.dragPasteboardChangeCount != sample.dragPasteboardChangeCount
                || $0.modifiers != sample.modifiers
        } ?? true
        if changed || decision != .none {
            Logger.wheel.notice("""
                relevé : bouton \(sample.isMouseDown ? "enfoncé" : "relâché", privacy: .public), \
                glisser #\(sample.dragPasteboardChangeCount, privacy: .public), \
                touches \(sample.modifiers.symbol.isEmpty ? "aucune" : sample.modifiers.symbol, privacy: .public), \
                décision \(String(describing: decision), privacy: .public)
                """)
        }
        last = sample
        if Date().timeIntervalSince(windowStart) >= 5 {
            let items = NSPasteboard(name: .drag).pasteboardItems?.count ?? 0
            let files = RadialMenuController.draggedFiles()
            let typed = files.compactMap(FileTypes.contentType).count
            let rate = samples
            Logger.wheel.notice("""
                rythme : \(rate, privacy: .public) relevés en 5 s ; presse-papiers de glisser : \
                \(items, privacy: .public) élément(s), \(files.count, privacy: .public) fichier(s), \(typed, privacy: .public) typé(s)
                """)
            samples = 0
            windowStart = Date()
        }
    }
}

extension Logger {
    static let wheel = Logger(subsystem: "com.example.bergamote", category: "camembert")
}

extension WheelModifier {
    init(_ flags: NSEvent.ModifierFlags) {
        self = []
        let flags = flags.intersection(.deviceIndependentFlagsMask)
        if flags.contains(.shift) { insert(.shift) }
        if flags.contains(.control) { insert(.control) }
        if flags.contains(.option) { insert(.option) }
        if flags.contains(.command) { insert(.command) }
    }
}
