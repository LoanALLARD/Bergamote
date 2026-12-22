import BergamoteCoreFFI
import CoreGraphics
import Foundation

/// Les réglages de l'écran « Redimensionner » : un cadre tiré sur l'image pour la recadrer, et
/// une taille finale saisie en pixels. Tout le calcul vient du cœur partagé
/// (`core/src/sizing.rs`) : même résultat, au pixel près, sur les trois systèmes.
public struct ImageEdit: Hashable, Sendable {
    /// Le côté que l'utilisateur a saisi ; l'autre suit les proportions du cadre.
    public enum Side: UInt8, Hashable, Sendable {
        case width = 0, height = 1
    }

    /// Ce que l'on attrape dans le cadre : l'intérieur (déplacer), un coin ou un bord.
    public enum Handle: Int32, Hashable, Sendable, CaseIterable {
        case move = 0, topLeft, top, topRight, right, bottomRight, bottom, bottomLeft, left
    }

    public static let fullFrame = CGRect(x: 0, y: 0, width: 1, height: 1)

    /// Cadre en fractions de l'image à l'endroit (0 à 1, origine en haut à gauche).
    public var frame = ImageEdit.fullFrame
    /// Proportions imposées au cadre, grand côté d'abord (`[16, 9]`), ou `nil` pour un cadre libre.
    public var ratio: [Int]?
    public var side = Side.width
    /// Taille saisie pour `side`, en pixels ; 0 : la taille du cadre.
    public var value = 0

    public init(frame: CGRect = ImageEdit.fullFrame, ratio: [Int]? = nil, side: Side = .width, value: Int = 0) {
        self.frame = frame
        self.ratio = ratio
        self.side = side
        self.value = value
    }

    /// Ce qu'il faut faire d'une image : garder `crop` (en pixels), puis ramener à `width` × `height`.
    public struct Plan: Equatable, Sendable {
        public let crop: CGRect
        public let width: Int
        public let height: Int
        /// Faux quand l'image sortirait telle quelle : pas de fichier à créer.
        public let changes: Bool

        /// Ajouté au nom du fichier produit : « photo (1920x1080).jpg ».
        public var suffix: String { ImageEdit.suffix(width: width, height: height) }
    }

    /// Zone gardée et taille finale pour une image de `width` × `height` pixels. On n'agrandit
    /// jamais : la taille saisie est ramenée à celle de la zone.
    public func plan(width: Int, height: Int) -> Plan {
        var out = [UInt32](repeating: 0, count: 6)
        let (ratioWidth, ratioHeight) = Self.ratioPair(ratio)
        let changes = bgm_edit_plan(
            UInt32(clamping: width), UInt32(clamping: height), Self.values(frame), ratioWidth, ratioHeight,
            side.rawValue, UInt32(clamping: value), &out)
        return Plan(
            crop: CGRect(x: Int(out[0]), y: Int(out[1]), width: Int(out[2]), height: Int(out[3])),
            width: Int(out[4]), height: Int(out[5]), changes: changes)
    }

    /// Proportions proposées pour le cadre : 1:1, 4:3, 3:2, 16:9.
    public static let ratios: [[Int]] = {
        guard let json = Core.take(bgm_frame_ratios()) else { return [] }
        return (try? JSONDecoder().decode([[Int]].self, from: Data(json.utf8))) ?? []
    }()

    /// Le plus grand cadre centré aux proportions données ; l'image entière pour `nil`.
    public static func frame(ratio: [Int]?, width: Int, height: Int) -> CGRect {
        var out = [Double](repeating: 0, count: 4)
        let (ratioWidth, ratioHeight) = ratioPair(ratio)
        bgm_ratio_frame(UInt32(clamping: width), UInt32(clamping: height), ratioWidth, ratioHeight, &out)
        return rect(out)
    }

    /// Ce qui se trouve sous `point` (en fractions de l'image) : une poignée, l'intérieur du
    /// cadre, ou rien. `tolerance` : distance à laquelle un bord s'attrape.
    public static func handle(at point: CGPoint, frame: CGRect, tolerance: CGSize) -> Handle? {
        Handle(rawValue: bgm_frame_handle_at(values(frame), point.x, point.y, tolerance.width, tolerance.height))
    }

    /// Le cadre après avoir tiré `handle` de `translation` (en fractions de l'image) depuis
    /// `start`, le cadre au début du geste.
    public static func drag(
        _ handle: Handle, by translation: CGSize, from start: CGRect, ratio: [Int]?, width: Int, height: Int
    ) -> CGRect {
        var out = [Double](repeating: 0, count: 4)
        let (ratioWidth, ratioHeight) = ratioPair(ratio)
        guard bgm_frame_drag(
            UInt32(clamping: width), UInt32(clamping: height), values(start), handle.rawValue,
            translation.width, translation.height, ratioWidth, ratioHeight, &out)
        else { return start }
        return rect(out)
    }

    public static func suffix(width: Int, height: Int) -> String {
        Core.take(bgm_size_suffix(UInt32(clamping: width), UInt32(clamping: height))) ?? ""
    }

    private static func values(_ frame: CGRect) -> [Double] {
        [frame.origin.x, frame.origin.y, frame.size.width, frame.size.height]
    }

    private static func rect(_ values: [Double]) -> CGRect {
        CGRect(x: values[0], y: values[1], width: values[2], height: values[3])
    }

    private static func ratioPair(_ ratio: [Int]?) -> (UInt32, UInt32) {
        guard let ratio, ratio.count == 2 else { return (0, 0) }
        return (UInt32(clamping: ratio[0]), UInt32(clamping: ratio[1]))
    }
}
