import CoreGraphics
import Foundation
import Testing
import UniformTypeIdentifiers
@testable import BergamoteKit

@Suite("Camembert : geste, géométrie, catalogue")
struct WheelTests {
    typealias Sample = WheelTriggerDetector.Sample

    @Test func tappingShiftWhileDraggingOpensConversionWheel() {
        var detector = WheelTriggerDetector()
        #expect(detector.update(Sample(isMouseDown: false, dragPasteboardChangeCount: 10, modifiers: [])) == .none)
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 10, modifiers: [])) == .none)
        // Pas encore de glisser : une touche seule ne fait rien.
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 10, modifiers: .shift)) == .none)
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 10, modifiers: [])) == .none)
        // Le Finder commence le glisser : le presse-papiers de glisser change.
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 11, modifiers: [])) == .none)
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 11, modifiers: .shift)) == .show(.conversion))
        // Maintenir la touche n'ouvre pas une seconde fois.
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 11, modifiers: .shift)) == .none)
        // ⌘ bascule sur le camembert d'outils, le relâchement du bouton ferme.
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 11, modifiers: .command)) == .show(.tools))
        #expect(detector.update(Sample(isMouseDown: false, dragPasteboardChangeCount: 11, modifiers: .command)) == .hide)
        #expect(detector.visible == nil)
    }

    @Test func lateMouseDownSampleStillSeesTheDrag() {
        var detector = WheelTriggerDetector()
        _ = detector.update(Sample(isMouseDown: false, dragPasteboardChangeCount: 4, modifiers: []))
        // Premier échantillon « bouton enfoncé » reçu après le début du glisser (moniteur en retard).
        _ = detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 5, modifiers: []))
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 5, modifiers: .shift)) == .show(.conversion))
    }

    /// Appui prolongé, tel que relevé dans les journaux d'un essai réel : ⇧ est maintenu avant le
    /// clic, puis le Finder démarre le glisser (#1257 → #1260) sans que la touche change.
    @Test func modifierHeldWhenTheDragStartsOpensTheWheel() {
        var detector = WheelTriggerDetector()
        _ = detector.update(Sample(isMouseDown: false, dragPasteboardChangeCount: 1257, modifiers: .shift))
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1257, modifiers: .shift)) == .none)
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1260, modifiers: .shift)) == .show(.conversion))
        // Toujours maintenu : pas de seconde ouverture, ni après une fermeture pendant le même glisser.
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1260, modifiers: .shift)) == .none)
        detector.dismiss()
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1260, modifiers: .shift)) == .none)
        // Le taper de nouveau rouvre.
        _ = detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1260, modifiers: []))
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1260, modifiers: .shift)) == .show(.conversion))
    }

    @Test func heldUnboundModifierDoesNothing() {
        var detector = WheelTriggerDetector()
        _ = detector.update(Sample(isMouseDown: false, dragPasteboardChangeCount: 1, modifiers: .option))
        _ = detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1, modifiers: .option))
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 2, modifiers: .option)) == .none)
    }

    @Test func customBindingsAndUnboundCombinations() {
        var detector = WheelTriggerDetector(bindings: [.control: .conversion, [.control, .option]: .tools])
        _ = detector.update(Sample(isMouseDown: false, dragPasteboardChangeCount: 0, modifiers: []))
        _ = detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1, modifiers: []))
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1, modifiers: .shift)) == .none)
        #expect(detector.update(Sample(isMouseDown: true, dragPasteboardChangeCount: 1, modifiers: [.control, .option])) == .show(.tools))
    }

    @Test func sliceGeometry() {
        let hit = { (x: CGFloat, y: CGFloat) in WheelGeometry.slice(at: CGPoint(x: x, y: y), count: 4, innerRadius: 50, outerRadius: 150) }
        #expect(hit(0, 100) == 0)    // en haut
        #expect(hit(100, 0) == 1)    // à droite
        #expect(hit(0, -100) == 2)   // en bas
        #expect(hit(-100, 0) == 3)   // à gauche
        #expect(hit(70, 72) == 0 || hit(70, 72) == 1)
        #expect(hit(10, 10) == nil)  // trou central
        #expect(hit(200, 0) == nil)  // hors du disque
        #expect(WheelGeometry.slice(at: CGPoint(x: -1, y: 100), count: 8, innerRadius: 50, outerRadius: 150) == 0)
    }

    @Test func conversionWheelAdaptsToInputs() {
        let writable: Set<UTType> = [.png, .jpeg, .heic, .tiff, .gif, .bmp]
        let forJPEG = FileActionCatalog.actions(for: .conversion, inputs: [.jpeg, .jpeg], writableImageTypes: writable)
        #expect(forJPEG.map(\.title) == ["PNG", "HEIC", "TIFF", "GIF", "BMP", "PDF"])
        #expect(forJPEG.last?.operation == .mergeIntoPDF)

        let forPDF = FileActionCatalog.actions(for: .conversion, inputs: [.pdf], writableImageTypes: writable)
        #expect(forPDF.map(\.operation) == [.renderPages(.png), .renderPages(.jpeg), .renderPages(.heic), .extractText])

        let forWord = FileActionCatalog.actions(for: .conversion, inputs: [.docx], writableImageTypes: writable)
        #expect(forWord.map(\.title) == ["PDF", "RTF", "TXT"])

        #expect(FileActionCatalog.actions(for: .conversion, inputs: [.mp3], writableImageTypes: writable).isEmpty)
    }

    @Test func commonActionsWhenTypesAreUnknown() {
        let writable: Set<UTType> = [.png, .jpeg]
        let conversion = FileActionCatalog.commonActions(for: .conversion, writableImageTypes: writable).map(\.title)
        #expect(conversion == ["PDF", "PNG", "JPEG", "TXT"])
        let tools = FileActionCatalog.commonActions(for: .tools).map(\.operation)
        #expect(tools.first == .compress && tools.contains(.makeSearchable) && tools.contains(.extractText))
    }

    @Test func toolsWheelAdaptsToInputs() {
        let forImages = FileActionCatalog.actions(for: .tools, inputs: [.png, .jpeg]).map(\.operation)
        #expect(forImages == [.compress, .resize, .stripMetadata, .makeSearchable, .mergeIntoPDF, .extractText])
        let forText = FileActionCatalog.actions(for: .tools, inputs: [.plainText]).map(\.operation)
        #expect(forText == [.extractText])
    }

    @Test func someSlicesOfferChoices() throws {
        let tools = FileActionCatalog.actions(for: .tools, inputs: [.jpeg])
        let compress = try #require(tools.first { $0.operation == .compress })
        #expect(compress.options.map(\.id) == ["light", "medium", "strong"])
        #expect(compress.choice(nil)?.id == "medium" && compress.choice(nil)?.quality == 60)
        #expect(compress.choice(2)?.maxSide == 1600)
        #expect(compress.choice(7) == nil)
        // « Redimensionner » n'a pas de choix tout faits : la part ouvre un écran.
        let resize = try #require(tools.first { $0.operation == .resize })
        #expect(resize.options.isEmpty && resize.choice(nil) == nil)
        // Un PDF : pas de niveaux, ni de redimensionnement.
        let forPDF = FileActionCatalog.actions(for: .tools, inputs: [.pdf])
        #expect(forPDF.allSatisfy { $0.options.isEmpty && $0.operation != .resize })
    }

    @Test func resizeScreenGeometry() {
        #expect(ImageEdit.ratios == [[1, 1], [4, 3], [3, 2], [16, 9]])
        let square = ImageEdit.frame(ratio: [1, 1], width: 4000, height: 3000)
        #expect(square == CGRect(x: 0.125, y: 0, width: 0.75, height: 1))
        #expect(ImageEdit.frame(ratio: nil, width: 4000, height: 3000) == ImageEdit.fullFrame)

        let tolerance = CGSize(width: 0.02, height: 0.02)
        #expect(ImageEdit.handle(at: CGPoint(x: 0.5, y: 0.5), frame: square, tolerance: tolerance) == .move)
        #expect(ImageEdit.handle(at: CGPoint(x: 0.875, y: 1), frame: square, tolerance: tolerance) == .bottomRight)
        #expect(ImageEdit.handle(at: CGPoint(x: 0.13, y: 0.5), frame: square, tolerance: tolerance) == .left)
        #expect(ImageEdit.handle(at: CGPoint(x: 0.05, y: 0.5), frame: square, tolerance: tolerance) == nil)

        // Le coin en bas à droite tiré vers le haut : le carré rétrécit depuis son coin opposé.
        let smaller = ImageEdit.drag(.bottomRight, by: CGSize(width: 0, height: -0.5), from: square, ratio: [1, 1], width: 4000, height: 3000)
        #expect(smaller == CGRect(x: 0.125, y: 0, width: 0.375, height: 0.5))
        // Cadre libre : un bord seul, arrêté au bord de l'image.
        let wider = ImageEdit.drag(.left, by: CGSize(width: -1, height: 0), from: square, ratio: nil, width: 4000, height: 3000)
        #expect(wider == CGRect(x: 0, y: 0, width: 0.875, height: 1))

        let plan = ImageEdit(frame: square, ratio: [1, 1], side: .height, value: 1000).plan(width: 4000, height: 3000)
        #expect(plan.crop == CGRect(x: 500, y: 0, width: 3000, height: 3000))
        #expect(plan.width == 1000 && plan.height == 1000 && plan.changes && plan.suffix == " (1000x1000)")
        // Rien de changé, ou une taille plus grande que l'image : rien à créer.
        #expect(!ImageEdit().plan(width: 4000, height: 3000).changes)
        let larger = ImageEdit(value: 9000).plan(width: 4000, height: 3000)
        #expect(!larger.changes && larger.width == 4000 && larger.height == 3000)
    }

    @Test func subRingGeometry() {
        let hit = { (x: CGFloat, y: CGFloat, expanded: (slice: Int, options: Int)?) in
            WheelGeometry.hit(at: CGPoint(x: x, y: y), count: 4, innerRadius: 50, outerRadius: 150, subOuterRadius: 210, expanded: expanded)
        }
        #expect(hit(0, 100, nil) == WheelGeometry.Hit(slice: 0))
        #expect(hit(0, 180, nil) == WheelGeometry.Hit())
        #expect(hit(0, 180, (0, 3)) == WheelGeometry.Hit(slice: 0, option: 1))
        #expect(hit(-90, 156, (0, 3)) == WheelGeometry.Hit(slice: 0, option: 0))
        #expect(hit(180, 0, (0, 3)) == WheelGeometry.Hit())  // hors de l'arc des choix
        #expect(hit(100, 0, (0, 3)) == WheelGeometry.Hit(slice: 1))  // une autre part
        #expect(abs(WheelGeometry.optionWidth(count: 8, options: 5) - .pi / 6) < 1e-9)
        #expect(abs(WheelGeometry.optionCenterAngle(parent: 1, count: 4, option: 1, options: 3) - .pi / 2) < 1e-9)
    }
}
