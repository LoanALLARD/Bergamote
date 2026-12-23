import AppKit
import BergamoteCoreFFI
import CoreText
import Foundation
import ImageIO
import PDFKit
import UniformTypeIdentifiers

public enum ConversionError: Error, LocalizedError {
    case unreadable(URL)
    case unreadableVideo(URL)
    case unsupportedOutput(String)
    case writeFailed(URL)

    public var errorDescription: String? {
        switch self {
        case .unreadable(let url): L("error.unreadable", ["name": url.lastPathComponent])
        case .unreadableVideo(let url): L("error.video_unreadable", ["system": "macOS", "name": url.lastPathComponent])
        case .unsupportedOutput(let type): L("error.unsupported_output", ["system": "macOS", "format": type])
        case .writeFailed(let url): L("error.write_failed", ["name": url.lastPathComponent])
        }
    }
}

/// Les opérations du camembert, uniquement avec les frameworks du système (ImageIO, PDFKit,
/// CoreText, AppKit). Les originaux ne sont jamais modifiés : chaque résultat est un nouveau
/// fichier, posé à côté de l'original ou dans `outputDirectory` s'il est fourni, sans jamais
/// écraser un fichier existant.
public struct FileConverter: Sendable {
    public var outputDirectory: URL?
    public var imageQuality = 0.85
    public var compressionQuality = 0.6
    public var compressionMaxPixelSize = 2560
    public var renderDPI: CGFloat = 150
    /// Résolution du rendu envoyé à l'OCR pour « Cherchable ».
    public var searchableOCRDPI: CGFloat = 220

    public init(outputDirectory: URL? = nil) {
        self.outputDirectory = outputDirectory
    }

    /// Formats d'image que cette version de macOS sait écrire.
    public static var writableImageTypes: Set<UTType> {
        Set((CGImageDestinationCopyTypeIdentifiers() as? [String] ?? []).compactMap { UTType($0) })
    }

    /// Exécute l'opération et renvoie les fichiers créés. `choice` est le choix du sous-anneau
    /// (niveau de compression), `edit` les réglages de l'écran « Redimensionner ». Une compression
    /// qui ne gagne rien ne produit pas de fichier, pas plus qu'une image que les réglages
    /// laisseraient telle quelle.
    public func perform(_ operation: FileAction.Operation, choice: ActionChoice? = nil, edit: ImageEdit? = nil, on urls: [URL]) throws -> [URL] {
        if let outputDirectory {
            try FileManager.default.createDirectory(at: outputDirectory, withIntermediateDirectories: true)
        }
        // Fichiers déposés sur le camembert : sous sandbox, l'accès n'est valable qu'entre start/stop.
        let scoped = urls.filter { $0.startAccessingSecurityScopedResource() }
        defer { scoped.forEach { $0.stopAccessingSecurityScopedResource() } }

        switch operation {
        case .convertImages(let type): return try urls.map { try convertImage($0, to: type) }
        case .renderPages(let type): return try urls.flatMap { try renderPages(of: $0, as: type) }
        case .textToPDF: return try urls.map(textToPDF)
        case .convertText(let type): return try urls.map { try convertText($0, to: type) }
        case .makeSearchable: return try urls.map(makeSearchable)
        case .compress: return try urls.compactMap { try compress($0, choice: choice) }
        case .resize: return try urls.compactMap { try resize($0, edit: edit ?? ImageEdit()) }
        case .stripMetadata: return try urls.map(stripMetadata)
        case .mergeIntoPDF: return [try mergeIntoPDF(urls)]
        case .extractText: return try urls.map(extractText)
        }
    }

    /// Message affiché au centre du camembert une fois l'action terminée.
    public static func summary(ofCreated count: Int) -> String {
        Core.take(bgm_created_summary(UInt32(clamping: count))) ?? ""
    }

    // MARK: Images

    func convertImage(_ url: URL, to type: UTType) throws -> URL {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil), CGImageSourceGetCount(source) > 0 else {
            throw ConversionError.unreadable(url)
        }
        let output = uniqueOutputURL(for: url, type: type)
        guard let destination = CGImageDestinationCreateWithURL(output as CFURL, type.identifier as CFString, 1, nil) else {
            throw ConversionError.unsupportedOutput(type.identifier)
        }
        let options = [kCGImageDestinationLossyCompressionQuality: imageQuality] as CFDictionary
        // JPEG et BMP n'ont pas de transparence : on aplatit sur du blanc plutôt que sur du noir.
        if type.conforms(to: .jpeg) || type.conforms(to: .bmp), let flattened = Self.flattenedOnWhite(source) {
            CGImageDestinationAddImage(destination, flattened, options)
        } else {
            CGImageDestinationAddImageFromSource(destination, source, 0, options)
        }
        guard CGImageDestinationFinalize(destination) else { throw ConversionError.writeFailed(output) }
        return output
    }

    /// Recadre l'image sur le cadre choisi puis la ramène à la taille saisie, sans jamais
    /// l'agrandir, dans son format d'origine. L'orientation est appliquée aux pixels.
    func resize(_ url: URL, edit: ImageEdit) throws -> URL? {
        let (source, size) = try Self.uprightSource(url)
        let plan = edit.plan(width: size.width, height: size.height)
        guard plan.changes else { return nil }
        guard let full = Self.upright(source, maxPixelSize: max(size.width, size.height)), let cropped = full.cropping(to: plan.crop) else {
            throw ConversionError.unreadable(url)
        }
        let exact = cropped.width == plan.width && cropped.height == plan.height
        let image = exact ? cropped : (Self.redrawn(cropped, width: plan.width, height: plan.height) ?? cropped)
        return try writeLikeSource(image, source: source, url: url, suffix: plan.suffix)
    }

    /// L'image à l'endroit, réduite pour l'aperçu de l'écran « Redimensionner », avec sa taille
    /// réelle en pixels.
    public static func preview(of url: URL, maxPixelSize: Int) throws -> (image: CGImage, width: Int, height: Int) {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        let (source, size) = try uprightSource(url)
        guard let image = upright(source, maxPixelSize: maxPixelSize) else { throw ConversionError.unreadable(url) }
        return (image, size.width, size.height)
    }

    /// Une image ou un PDF ; les vidéos, bien plus longues, passent par `compress(_:choice:progress:)`.
    func compress(_ url: URL, choice: ActionChoice? = nil) throws -> URL? {
        let type = FileTypes.contentType(of: url) ?? .data
        let suffix = choice?.suffix ?? L("suffix.compressed")
        let output: URL
        if type.conforms(to: .pdf) {
            guard let pdf = PDFDocument(url: url) else { throw ConversionError.unreadable(url) }
            output = uniqueOutputURL(for: url, suffix: suffix, type: .pdf)
            guard pdf.write(to: output, withOptions: [.saveImagesAsJPEGOption: true, .optimizeImagesForScreenOption: true]) else {
                throw ConversionError.writeFailed(output)
            }
        } else {
            guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
                  let image = Self.upright(source, maxPixelSize: choice?.maxSide ?? compressionMaxPixelSize)
            else { throw ConversionError.unreadable(url) }
            let outputType: UTType = Self.hasAlpha(image) ? .png : .jpeg
            output = uniqueOutputURL(for: url, suffix: suffix, type: outputType)
            try write(image, to: output, type: outputType, quality: choice?.quality.map { Double($0) / 100 } ?? compressionQuality)
        }
        if Self.size(of: output) >= Self.size(of: url) {
            try? FileManager.default.removeItem(at: output)
            return nil
        }
        return output
    }

    /// Retire EXIF, GPS, IPTC et XMP sans réencoder quand le format le permet (JPEG, PNG, TIFF) ;
    /// l'orientation est conservée pour que la photo reste à l'endroit. Pour un PDF : auteur, titre…
    func stripMetadata(_ url: URL) throws -> URL {
        let type = FileTypes.contentType(of: url) ?? .data
        let output = uniqueOutputURL(for: url, suffix: L("suffix.no_metadata"), type: type)
        if type.conforms(to: .pdf) {
            guard let pdf = PDFDocument(url: url) else { throw ConversionError.unreadable(url) }
            pdf.documentAttributes = [:]
            guard pdf.write(to: output) else { throw ConversionError.writeFailed(output) }
            return output
        }
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil), let sourceType = CGImageSourceGetType(source) else {
            throw ConversionError.unreadable(url)
        }
        let orientation = (CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any])?[kCGImagePropertyOrientation]
        let metadata = CGImageMetadataCreateMutable()
        if let orientation {
            CGImageMetadataSetValueMatchingImageProperty(
                metadata, kCGImagePropertyTIFFDictionary, kCGImagePropertyTIFFOrientation, orientation as CFTypeRef)
        }
        if let destination = CGImageDestinationCreateWithURL(output as CFURL, sourceType, 1, nil),
           CGImageDestinationCopyImageSource(destination, source, [
               kCGImageDestinationMetadata: metadata,
               kCGImageDestinationMergeMetadata: false,
               kCGImageMetadataShouldExcludeGPS: true,
           ] as CFDictionary, nil) {
            return output  // CopyImageSource finalise lui-même la destination
        }
        // Formats sans réécriture sans perte (HEIC…) : réencodage sans les dictionnaires sensibles.
        try? FileManager.default.removeItem(at: output)
        guard let destination = CGImageDestinationCreateWithURL(output as CFURL, sourceType, 1, nil) else {
            throw ConversionError.unsupportedOutput(sourceType as String)
        }
        var tiff: [CFString: Any] = [:]
        if let orientation { tiff[kCGImagePropertyTIFFOrientation] = orientation }
        CGImageDestinationAddImageFromSource(destination, source, 0, [
            kCGImagePropertyExifDictionary: kCFNull as Any,
            kCGImagePropertyGPSDictionary: kCFNull as Any,
            kCGImagePropertyIPTCDictionary: kCFNull as Any,
            kCGImagePropertyTIFFDictionary: tiff,
            kCGImageDestinationLossyCompressionQuality: 1.0,
        ] as CFDictionary)
        guard CGImageDestinationFinalize(destination) else { throw ConversionError.writeFailed(output) }
        return output
    }

    // MARK: PDF

    /// PDF et images assemblés dans l'ordre, une page par image.
    func mergeIntoPDF(_ urls: [URL]) throws -> URL {
        guard let first = urls.first else { throw ConversionError.writeFailed(outputDirectory ?? URL(fileURLWithPath: "/")) }
        let merged = PDFDocument()
        for url in urls {
            for page in try Self.pages(of: url) {
                merged.insert(page, at: merged.pageCount)
            }
        }
        let output = uniqueOutputURL(for: first, suffix: urls.count > 1 ? L("suffix.merged") : "", type: .pdf)
        guard merged.write(to: output) else { throw ConversionError.writeFailed(output) }
        return output
    }

    func renderPages(of url: URL, as type: UTType) throws -> [URL] {
        guard let pdf = PDFDocument(url: url) else { throw ConversionError.unreadable(url) }
        var outputs: [URL] = []
        for index in 0..<pdf.pageCount {
            guard let page = pdf.page(at: index), let image = PDFRendering.image(of: page, dpi: renderDPI) else { continue }
            let output = uniqueOutputURL(for: url, suffix: pdf.pageCount > 1 ? "-p\(index + 1)" : "", type: type)
            try write(image, to: output, type: type, quality: imageQuality)
            outputs.append(output)
        }
        return outputs
    }

    /// Ajoute une couche de texte invisible issue de l'OCR : le document devient sélectionnable
    /// et cherchable partout, y compris dans Spotlight et Aperçu. Chaque page est redessinée telle
    /// quelle, puis le texte reconnu par Vision est posé par-dessus, invisible, à sa place.
    func makeSearchable(_ url: URL) throws -> URL {
        let pages = try Self.pages(of: url)
        let output = uniqueOutputURL(for: url, suffix: L("suffix.searchable"), type: .pdf)
        guard let context = CGContext(output as CFURL, mediaBox: nil, nil) else { throw ConversionError.writeFailed(output) }
        let ocr = VisionOCR()
        for page in pages {
            let box = page.bounds(for: .mediaBox)
            var mediaBox = CGRect(origin: .zero, size: box.size)
            let lines = try PDFRendering.image(of: page, dpi: searchableOCRDPI).map(ocr.lines(in:)) ?? []
            context.beginPage(mediaBox: &mediaBox)
            context.saveGState()
            context.translateBy(x: -box.minX, y: -box.minY)
            page.draw(with: .mediaBox, to: context)
            context.restoreGState()
            Self.drawInvisibleText(lines, in: mediaBox, context: context)
            context.endPage()
        }
        context.closePDF()
        return output
    }

    /// Pose chaque ligne dans son cadre, étirée à sa largeur, en mode « invisible » : le texte
    /// se sélectionne et se cherche, mais ne se voit pas.
    static func drawInvisibleText(_ lines: [VisionOCR.Line], in page: CGRect, context: CGContext) {
        context.saveGState()
        context.setTextDrawingMode(.invisible)
        for line in lines where !line.text.isEmpty {
            let frame = CGRect(
                x: line.box.minX * page.width, y: line.box.minY * page.height,
                width: line.box.width * page.width, height: line.box.height * page.height)
            let font = CTFontCreateWithName("Helvetica" as CFString, max(frame.height * 0.85, 1), nil)
            let text = NSAttributedString(string: line.text, attributes: [NSAttributedString.Key(kCTFontAttributeName as String): font])
            let typeset = CTLineCreateWithAttributedString(text)
            let width = CTLineGetTypographicBounds(typeset, nil, nil, nil)
            guard width > 0 else { continue }
            context.saveGState()
            // La ligne de base est un peu au-dessus du bas du cadre (jambages).
            context.translateBy(x: frame.minX, y: frame.minY + frame.height * 0.2)
            context.scaleBy(x: frame.width / width, y: 1)
            for run in CTLineGetGlyphRuns(typeset) as? [CTRun] ?? [] {
                let count = CTRunGetGlyphCount(run)
                var glyphs = [CGGlyph](repeating: 0, count: count)
                var positions = [CGPoint](repeating: .zero, count: count)
                CTRunGetGlyphs(run, CFRange(location: 0, length: count), &glyphs)
                CTRunGetPositions(run, CFRange(location: 0, length: count), &positions)
                let attributes = CTRunGetAttributes(run) as NSDictionary
                let runFont = attributes[kCTFontAttributeName as String].map { $0 as! CTFont } ?? font
                CTFontDrawGlyphs(runFont, glyphs, positions, count, context)
            }
            context.restoreGState()
        }
        context.restoreGState()
    }

    // MARK: Texte

    func textToPDF(_ url: URL) throws -> URL {
        let text = try Self.attributedText(of: url)
        let output = uniqueOutputURL(for: url, type: .pdf)
        var box = CGRect(x: 0, y: 0, width: 595, height: 842)  // A4
        guard let context = CGContext(output as CFURL, mediaBox: &box, nil) else { throw ConversionError.writeFailed(output) }
        let framesetter = CTFramesetterCreateWithAttributedString(text)
        let path = CGPath(rect: box.insetBy(dx: 56, dy: 64), transform: nil)
        var location = 0
        repeat {
            context.beginPDFPage(nil)
            let frame = CTFramesetterCreateFrame(framesetter, CFRange(location: location, length: 0), path, nil)
            CTFrameDraw(frame, context)
            context.endPDFPage()
            let visible = CTFrameGetVisibleStringRange(frame)
            guard visible.length > 0 else { break }
            location += visible.length
        } while location < text.length
        context.closePDF()
        return output
    }

    func convertText(_ url: URL, to type: UTType) throws -> URL {
        let text = try Self.attributedText(of: url)
        var attributes: [NSAttributedString.DocumentAttributeKey: Any] = [:]
        if type.conforms(to: .rtf) {
            attributes[.documentType] = NSAttributedString.DocumentType.rtf
        } else if type.conforms(to: .plainText) {
            attributes[.documentType] = NSAttributedString.DocumentType.plain
            attributes[.characterEncoding] = String.Encoding.utf8.rawValue
        } else {
            attributes[.documentType] = NSAttributedString.DocumentType.officeOpenXML
        }
        let data = try text.data(from: NSRange(location: 0, length: text.length), documentAttributes: attributes)
        let output = uniqueOutputURL(for: url, type: type)
        try data.write(to: output)
        return output
    }

    func extractText(_ url: URL) throws -> URL {
        let text = try TextExtractor().text(of: url)
        let output = uniqueOutputURL(for: url, type: .plainText)
        try text.write(to: output, atomically: true, encoding: .utf8)
        return output
    }

    // MARK: Outils

    /// `nom.ext`, puis `nom 2.ext`, `nom 3.ext`… à côté de l'original : on n'écrase jamais rien.
    func uniqueOutputURL(for source: URL, suffix: String = "", type: UTType, extension kept: String? = nil) -> URL {
        let ext = kept ?? type.preferredFilenameExtension ?? "bin"
        let path = Core.take(bgm_unique_output_path(source.path, suffix, ext, outputDirectory?.path))
        return path.map { URL(fileURLWithPath: $0) } ?? source.deletingPathExtension().appendingPathExtension(ext)
    }

    func write(_ image: CGImage, to url: URL, type: UTType, quality: Double) throws {
        guard let destination = CGImageDestinationCreateWithURL(url as CFURL, type.identifier as CFString, 1, nil) else {
            throw ConversionError.unsupportedOutput(type.identifier)
        }
        let toWrite = (type.conforms(to: .jpeg) && Self.hasAlpha(image)) ? (Self.flattenedOnWhite(image) ?? image) : image
        CGImageDestinationAddImage(destination, toWrite, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
        guard CGImageDestinationFinalize(destination) else { throw ConversionError.writeFailed(url) }
    }

    /// Source de l'image et sa taille en pixels, une fois l'orientation EXIF appliquée.
    static func uprightSource(_ url: URL) throws -> (source: CGImageSource, size: (width: Int, height: Int)) {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil),
              let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = properties[kCGImagePropertyPixelWidth] as? Int, let height = properties[kCGImagePropertyPixelHeight] as? Int,
              width > 0, height > 0
        else { throw ConversionError.unreadable(url) }
        // Orientations 5 à 8 : l'image est couchée, largeur et hauteur s'échangent.
        let turned = (properties[kCGImagePropertyOrientation] as? Int).map { (5...8).contains($0) } ?? false
        return (source, turned ? (height, width) : (width, height))
    }

    /// L'image à l'endroit, réduite pour que son plus grand côté tienne dans `maxPixelSize`
    /// (jamais agrandie).
    static func upright(_ source: CGImageSource, maxPixelSize: Int) -> CGImage? {
        CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: maxPixelSize,
        ] as CFDictionary)
    }

    static func redrawn(_ image: CGImage, width: Int, height: Int) -> CGImage? {
        let alpha: CGImageAlphaInfo = hasAlpha(image) ? .premultipliedLast : .noneSkipLast
        guard let context = CGContext(
            data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: alpha.rawValue)
        else { return nil }
        context.interpolationQuality = .high
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        return context.makeImage()
    }

    /// Écrit l'image dans le format de l'original quand macOS sait l'écrire ; sinon en PNG s'il
    /// y a de la transparence, en JPEG autrement.
    func writeLikeSource(_ image: CGImage, source: CGImageSource, url: URL, suffix: String) throws -> URL {
        let original = (CGImageSourceGetType(source) as String?).flatMap { UTType($0) }
        let type = original.flatMap { Self.writableImageTypes.contains($0) ? $0 : nil } ?? (Self.hasAlpha(image) ? .png : .jpeg)
        // Même format : on garde aussi l'extension telle que l'original l'écrit (« .jpg », « .tif »).
        let kept = type == original && !url.pathExtension.isEmpty ? url.pathExtension : nil
        let output = uniqueOutputURL(for: url, suffix: suffix, type: type, extension: kept)
        try write(image, to: output, type: type, quality: imageQuality)
        return output
    }

    static func pages(of url: URL) throws -> [PDFPage] {
        let type = FileTypes.contentType(of: url) ?? .data
        if type.conforms(to: .pdf) {
            guard let pdf = PDFDocument(url: url) else { throw ConversionError.unreadable(url) }
            return (0..<pdf.pageCount).compactMap { pdf.page(at: $0)?.copy() as? PDFPage }
        }
        guard type.conforms(to: .image), let image = NSImage(contentsOf: url), let page = PDFPage(image: image) else {
            throw ConversionError.unreadable(url)
        }
        return [page]
    }

    static func attributedText(of url: URL) throws -> NSAttributedString {
        let type = FileTypes.contentType(of: url) ?? .plainText
        if type.conforms(to: .plainText) {
            let text = try (try? String(contentsOf: url, encoding: .utf8)) ?? String(contentsOf: url, encoding: .isoLatin1)
            return NSAttributedString(string: text, attributes: [.font: NSFont.systemFont(ofSize: 11)])
        }
        return try NSAttributedString(url: url, options: [:], documentAttributes: nil)
    }

    static func hasAlpha(_ image: CGImage) -> Bool {
        ![.none, .noneSkipFirst, .noneSkipLast].contains(image.alphaInfo)
    }

    static func flattenedOnWhite(_ source: CGImageSource) -> CGImage? {
        guard let image = CGImageSourceCreateImageAtIndex(source, 0, nil), hasAlpha(image) else { return nil }
        return flattenedOnWhite(image)
    }

    static func flattenedOnWhite(_ image: CGImage) -> CGImage? {
        guard let context = CGContext(
            data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
        else { return nil }
        let rect = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        context.setFillColor(.white)
        context.fill(rect)
        context.draw(image, in: rect)
        return context.makeImage()
    }

    static func size(of url: URL) -> Int64 {
        ((try? FileManager.default.attributesOfItem(atPath: url.path)[.size]) as? NSNumber)?.int64Value ?? 0
    }
}
