import AppKit
import BergamoteKit
import Observation
import SwiftUI

/// État de l'écran « Redimensionner » : les images déposées, l'aperçu de la première et les
/// réglages en cours.
@MainActor
@Observable
final class ResizeEditorModel {
    let files: [URL]
    /// La première image, à l'endroit, réduite pour l'affichage.
    let preview: CGImage
    /// Taille réelle de cette image, en pixels.
    let imageSize: (width: Int, height: Int)
    var edit = ImageEdit()
    var status: RadialMenuModel.Status = .idle

    init(files: [URL], preview: CGImage, imageSize: (width: Int, height: Int)) {
        self.files = files
        self.preview = preview
        self.imageSize = imageSize
    }

    /// Zone gardée et taille finale de l'image de l'aperçu.
    var plan: ImageEdit.Plan { edit.plan(width: imageSize.width, height: imageSize.height) }

    var title: String {
        files.count == 1
            ? L("editor.title_one", ["name": files[0].lastPathComponent])
            : L("editor.title_many", ["count": String(files.count)])
    }

    /// Impose des proportions au cadre (le plus grand cadre centré), ou le libère en le laissant
    /// où il est.
    func select(ratio: [Int]?) {
        edit.ratio = ratio
        if ratio != nil {
            edit.frame = ImageEdit.frame(ratio: ratio, width: imageSize.width, height: imageSize.height)
        }
    }

    func drag(_ handle: ImageEdit.Handle, by translation: CGSize, from start: CGRect) {
        edit.frame = ImageEdit.drag(handle, by: translation, from: start, ratio: edit.ratio, width: imageSize.width, height: imageSize.height)
    }

    func setSize(_ side: ImageEdit.Side, to value: Int) {
        edit.side = side
        edit.value = max(value, 0)
    }

    func reset() {
        edit = ImageEdit()
    }
}

/// L'écran qui s'ouvre quand des images sont lâchées sur « Redimensionner » : un aperçu avec un
/// cadre à tirer pour recadrer, et la largeur et la hauteur finales, liées entre elles.
struct ResizeEditorView: View {
    static let width: CGFloat = 580
    static let previewSize = CGSize(width: 540, height: 360)

    @Bindable var model: ResizeEditorModel
    let cancel: () -> Void
    let create: () -> Void

    @FocusState private var focused: ImageEdit.Side?
    /// Texte en cours de saisie dans le champ qui a le focus.
    @State private var typed = ""

    private var isBusy: Bool {
        switch model.status {
        case .working, .done: true
        case .idle, .failed: false
        }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            FramePreview(model: model)
                .frame(width: Self.previewSize.width, height: Self.previewSize.height)
                .background(Color.primary.opacity(0.06), in: RoundedRectangle(cornerRadius: 8))
                .disabled(isBusy)

            Text(model.files.count > 1 ? L("editor.batch", ["count": String(model.files.count)]) : L("editor.hint"))
                .font(.callout)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)

            Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 10) {
                GridRow {
                    Text(L("editor.frame"))
                    Picker(L("editor.frame"), selection: Binding(get: { model.edit.ratio }, set: { model.select(ratio: $0) })) {
                        Text(L("editor.free")).tag([Int]?.none)
                        ForEach(ImageEdit.ratios, id: \.self) { ratio in
                            Text("\(ratio[0]):\(ratio[1])").tag([Int]?.some(ratio))
                        }
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()
                    .fixedSize()
                }
                GridRow {
                    Text(L("editor.width"))
                    HStack(spacing: 8) {
                        sizeField(.width)
                        Image(systemName: "link").foregroundStyle(.secondary)
                        Text(L("editor.height"))
                        sizeField(.height)
                        Text("px").foregroundStyle(.secondary)
                        Spacer()
                        Button(L("editor.reset")) {
                            focused = nil
                            model.reset()
                        }
                        .disabled(model.edit == ImageEdit())
                    }
                }
            }
            .disabled(isBusy)

            Divider()

            HStack(spacing: 10) {
                StatusLine(model: model)
                Spacer()
                Button(L("editor.cancel"), action: cancel)
                    .keyboardShortcut(.cancelAction)
                Button(L("editor.create"), action: create)
                    .keyboardShortcut(.defaultAction)
                    .disabled(isBusy)
            }
        }
        .padding(20)
        .frame(width: Self.width)
        .onChange(of: focused) { _, side in
            // Le champ qui prend le focus part de la valeur affichée ; celui qui le perd la retrouve.
            typed = side.map { String(value(of: $0)) } ?? ""
        }
        // Le cadre ou ses proportions ont changé : le champ en cours de saisie suit lui aussi.
        .onChange(of: model.edit.frame) { showFinalSize() }
        .onChange(of: model.edit.ratio) { showFinalSize() }
    }

    private func showFinalSize() {
        if let focused { typed = String(value(of: focused)) }
    }

    private func value(of side: ImageEdit.Side) -> Int {
        side == .width ? model.plan.width : model.plan.height
    }

    /// Un champ de taille : pendant la saisie il garde ce qui est tapé, et l'autre champ suit ;
    /// sinon il affiche la taille finale, ramenée à celle du cadre si elle la dépassait.
    private func sizeField(_ side: ImageEdit.Side) -> some View {
        TextField(
            "",
            text: Binding(
                get: { focused == side ? typed : String(value(of: side)) },
                set: { text in
                    let digits = String(text.filter(\.isWholeNumber).prefix(6))
                    typed = digits
                    if focused == side { model.setSize(side, to: Int(digits) ?? 0) }
                })
        )
        .textFieldStyle(.roundedBorder)
        .multilineTextAlignment(.trailing)
        .monospacedDigit()
        .frame(width: 76)
        .focused($focused, equals: side)
        .onSubmit(create)
        .accessibilityLabel(L(side == .width ? "editor.width" : "editor.height"))
    }
}

/// En bas à gauche : la taille d'origine, puis l'avancement et le résultat.
private struct StatusLine: View {
    let model: ResizeEditorModel

    var body: some View {
        switch model.status {
        case .idle:
            Text(L("editor.original", ["width": String(model.imageSize.width), "height": String(model.imageSize.height)]))
                .font(.callout)
                .foregroundStyle(.secondary)
        case .working:
            ProgressView().controlSize(.small)
        case .done(let message):
            Label(message, systemImage: "checkmark.circle.fill")
                .font(.callout)
                .foregroundStyle(.green)
        case .failed(let message):
            Label(message, systemImage: "exclamationmark.triangle.fill")
                .font(.callout)
                .foregroundStyle(.red)
                .lineLimit(2)
        }
    }
}

/// L'aperçu et son cadre. Ce qui est hors du cadre est assombri ; les huit poignées et
/// l'intérieur se tirent à la souris. Où tombe le pointeur et ce que devient le cadre sont
/// décidés par le cœur partagé.
struct FramePreview: View {
    /// Marge autour de l'image, pour que les poignées des bords restent visibles.
    static let margin: CGFloat = 12
    /// Distance, en points, à laquelle une poignée s'attrape.
    static let grip: CGFloat = 10

    let model: ResizeEditorModel
    @State private var dragging: (handle: ImageEdit.Handle, start: CGRect)?

    var body: some View {
        GeometryReader { geometry in
            let area = Self.imageRect(in: geometry.size, image: model.imageSize)
            ZStack(alignment: .topLeading) {
                Image(decorative: model.preview, scale: 1)
                    .resizable()
                    .interpolation(.medium)
                    .frame(width: area.width, height: area.height)
                    .offset(x: area.minX, y: area.minY)
                Canvas { context, _ in
                    Self.draw(frame: model.edit.frame, over: area, in: &context)
                }
            }
            .frame(width: geometry.size.width, height: geometry.size.height, alignment: .topLeading)
            .contentShape(Rectangle())
            .gesture(
                DragGesture(minimumDistance: 0, coordinateSpace: .local)
                    .onChanged { value in
                        if dragging == nil {
                            let start = CGPoint(x: (value.startLocation.x - area.minX) / area.width, y: (value.startLocation.y - area.minY) / area.height)
                            let tolerance = CGSize(width: Self.grip / area.width, height: Self.grip / area.height)
                            guard let handle = ImageEdit.handle(at: start, frame: model.edit.frame, tolerance: tolerance) else { return }
                            dragging = (handle, model.edit.frame)
                        }
                        if let dragging {
                            let translation = CGSize(width: value.translation.width / area.width, height: value.translation.height / area.height)
                            model.drag(dragging.handle, by: translation, from: dragging.start)
                        }
                    }
                    .onEnded { _ in dragging = nil }
            )
        }
    }

    /// Place de l'image dans l'aperçu : entière, centrée, sans être agrandie au-delà de la place.
    static func imageRect(in size: CGSize, image: (width: Int, height: Int)) -> CGRect {
        let room = CGSize(width: max(size.width - margin * 2, 1), height: max(size.height - margin * 2, 1))
        let scale = min(room.width / CGFloat(max(image.width, 1)), room.height / CGFloat(max(image.height, 1)))
        let fitted = CGSize(width: CGFloat(image.width) * scale, height: CGFloat(image.height) * scale)
        return CGRect(x: (size.width - fitted.width) / 2, y: (size.height - fitted.height) / 2, width: fitted.width, height: fitted.height)
    }

    /// Le cadre, en points de la vue.
    static func frameRect(_ frame: CGRect, in area: CGRect) -> CGRect {
        CGRect(
            x: area.minX + frame.minX * area.width, y: area.minY + frame.minY * area.height,
            width: frame.width * area.width, height: frame.height * area.height)
    }

    private static func draw(frame: CGRect, over area: CGRect, in context: inout GraphicsContext) {
        let kept = frameRect(frame, in: area)
        var shade = Path(area)
        shade.addRect(kept)
        context.fill(shade, with: .color(.black.opacity(0.55)), style: FillStyle(eoFill: true))

        // Tiers, pour composer.
        var thirds = Path()
        for step in [1.0 / 3, 2.0 / 3] {
            thirds.move(to: CGPoint(x: kept.minX + kept.width * step, y: kept.minY))
            thirds.addLine(to: CGPoint(x: kept.minX + kept.width * step, y: kept.maxY))
            thirds.move(to: CGPoint(x: kept.minX, y: kept.minY + kept.height * step))
            thirds.addLine(to: CGPoint(x: kept.maxX, y: kept.minY + kept.height * step))
        }
        context.stroke(thirds, with: .color(.white.opacity(0.35)), lineWidth: 0.5)
        context.stroke(Path(kept.insetBy(dx: -0.5, dy: -0.5)), with: .color(.black.opacity(0.5)), lineWidth: 1)
        context.stroke(Path(kept), with: .color(.white), lineWidth: 1.5)

        for x in [kept.minX, kept.midX, kept.maxX] {
            for y in [kept.minY, kept.midY, kept.maxY] where !(x == kept.midX && y == kept.midY) {
                let handle = Path(ellipseIn: CGRect(x: x - 5, y: y - 5, width: 10, height: 10))
                context.fill(handle, with: .color(.white))
                context.stroke(handle, with: .color(.black.opacity(0.45)), lineWidth: 1)
            }
        }
    }
}
