// Cullinator develop helper: draws an edited photo with Apple Core Image. Long-lived: one JSON
// request per line on stdin, {"id","path","long","edit","orientation"}; each reply on stdout is a
// 4-byte little-endian header length, the header JSON {"id","ok","error"?,"as_shot"?,"len"},
// then `len` bytes of JPEG. Reads photos only; never writes a file.
import CoreImage
import Foundation
import ImageIO
import UniformTypeIdentifiers

let ctx = CIContext(options: [.cacheIntermediates: false, .workingColorSpace: CGColorSpace(name: CGColorSpace.extendedLinearSRGB)!])
let srgb = CGColorSpace(name: CGColorSpace.sRGB)!

// The most recently opened photo stays open, so slider changes skip the open.
var openPath: String = ""
var raw: CIRAWFilter? = nil
var plain: CIImage? = nil
var asShot: (Float, Float)? = nil

func num(_ d: [String: Any], _ k: String) -> Double { (d[k] as? NSNumber)?.doubleValue ?? 0 }

func open(_ path: String) -> Bool {
    if path == openPath && (raw != nil || plain != nil) { return true }
    openPath = ""; raw = nil; plain = nil; asShot = nil
    let url = URL(fileURLWithPath: path)
    if let f = CIRAWFilter(imageURL: url), f.outputImage != nil {
        raw = f
        asShot = (f.neutralTemperature, f.neutralTint)
    } else if let img = CIImage(contentsOf: url, options: [.applyOrientationProperty: true]) {
        plain = img
    } else {
        return false
    }
    openPath = path
    return true
}

/// The largest centred rectangle with the image's proportions inside it turned by `deg`.
func maxUpright(_ w: Double, _ h: Double, _ deg: Double) -> (Double, Double) {
    let t = abs(deg) * .pi / 180
    let s = min(1, min(w / (w * cos(t) + h * sin(t)), h / (w * sin(t) + h * cos(t))))
    return (w * s, h * s)
}

func develop(_ req: [String: Any]) -> (Data?, String?) {
    guard let path = req["path"] as? String, open(path) else { return (nil, "Core Image cannot open this photo") }
    let e = req["edit"] as? [String: Any] ?? [:]
    let long = num(req, "long")
    let rotate = Int(num(e, "rotate"))
    let angle = num(e, "angle")
    let crop = e["crop"] as? [String: Any]
    // How much of the long side survives straighten and crop, so we decode no more than needed.
    var kept = 1.0
    if let c = crop { kept *= min(num(c, "right") - num(c, "left"), num(c, "bottom") - num(c, "top")) }
    kept = max(0.05, kept)

    var img: CIImage
    if let f = raw {
        let native = max(f.nativeSize.width, f.nativeSize.height)
        f.scaleFactor = long > 0 ? Float(min(1, long / (Double(native) * kept))) : 1
        f.exposure = Float(num(e, "exposure"))
        if let (t, ti) = asShot {
            f.neutralTemperature = t + Float(num(e, "temperature"))
            f.neutralTint = ti + Float(num(e, "tint"))
        }
        if #available(macOS 26.0, *), f.isHighlightRecoverySupported { f.isHighlightRecoveryEnabled = true }
        guard let o = f.outputImage else { return (nil, "Core Image could not develop this photo") }
        img = o
    } else {
        img = plain!
        let native = max(img.extent.width, img.extent.height)
        if long > 0 {
            let s = min(1, long / (Double(native) * kept))
            if s < 1 { img = img.transformed(by: CGAffineTransform(scaleX: s, y: s)) }
        }
        if num(e, "exposure") != 0 {
            img = img.applyingFilter("CIExposureAdjust", parameters: [kCIInputEVKey: num(e, "exposure")])
        }
        let temp = num(e, "temperature"), tint = num(e, "tint")
        if temp != 0 || tint != 0 {
            img = img.applyingFilter("CITemperatureAndTint", parameters: [
                "inputNeutral": CIVector(x: 6500 - temp, y: -tint),
                "inputTargetNeutral": CIVector(x: 6500, y: 0),
            ])
        }
    }
    // Highlights −100…0 pull bright areas down; shadows −100…100 darken or lift dark areas.
    let hl = num(e, "highlights"), sh = num(e, "shadows")
    if hl != 0 || sh != 0 {
        img = img.applyingFilter("CIHighlightShadowAdjust", parameters: [
            "inputHighlightAmount": 1 + min(0, hl) / 100,
            "inputShadowAmount": sh / 100,
        ])
    }
    // Geometry, in the same order as imaging::apply_geometry: rotate, straighten, crop.
    switch rotate {
    case 90: img = img.oriented(.right)
    case 180: img = img.oriented(.down)
    case 270: img = img.oriented(.left)
    default: break
    }
    img = img.transformed(by: CGAffineTransform(translationX: -img.extent.origin.x, y: -img.extent.origin.y))
    let (w, h) = (Double(img.extent.width), Double(img.extent.height))
    if angle != 0 {
        let (mw, mh) = maxUpright(w, h, angle)
        let turn = CGAffineTransform(translationX: w / 2, y: h / 2).rotated(by: -angle * .pi / 180).translatedBy(x: -w / 2, y: -h / 2)
        img = img.transformed(by: turn).cropped(to: CGRect(x: (w - mw) / 2, y: (h - mh) / 2, width: mw, height: mh))
        img = img.transformed(by: CGAffineTransform(translationX: -img.extent.origin.x, y: -img.extent.origin.y))
    }
    if let c = crop {
        let (cw, ch) = (Double(img.extent.width), Double(img.extent.height))
        let l = num(c, "left"), t = num(c, "top"), r = num(c, "right"), b = num(c, "bottom")
        // Our crop runs top-down; Core Image's y runs bottom-up.
        img = img.cropped(to: CGRect(x: l * cw, y: (1 - b) * ch, width: (r - l) * cw, height: (b - t) * ch).integral)
        img = img.transformed(by: CGAffineTransform(translationX: -img.extent.origin.x, y: -img.extent.origin.y))
    }
    if long > 0 {
        let s = long / Double(max(img.extent.width, img.extent.height))
        if s < 1 {
            img = img.applyingFilter("CILanczosScaleTransform", parameters: [kCIInputScaleKey: s, kCIInputAspectRatioKey: 1])
            img = img.transformed(by: CGAffineTransform(translationX: -img.extent.origin.x, y: -img.extent.origin.y))
        }
    }
    let bounds = CGRect(x: 0, y: 0, width: img.extent.width.rounded(.down), height: img.extent.height.rounded(.down))
    let (pw, ph) = (Int(bounds.width), Int(bounds.height))
    guard pw > 0, ph > 0 else { return (nil, "the edit leaves no picture") }
    // Pixels go into our own buffer so all the work is done before we reply.
    let rowBytes = pw * 4
    let pixels = NSMutableData(length: rowBytes * ph)!
    ctx.render(img, toBitmap: pixels.mutableBytes, rowBytes: rowBytes, bounds: bounds, format: .RGBA8, colorSpace: srgb)
    guard let provider = CGDataProvider(data: pixels),
          let cg = CGImage(width: pw, height: ph, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: rowBytes, space: srgb,
                           bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider,
                           decode: nil, shouldInterpolate: false, intent: .defaultIntent)
    else { return (nil, "could not draw the photo") }
    let out = NSMutableData()
    guard let dest = CGImageDestinationCreateWithData(out as CFMutableData, UTType.jpeg.identifier as CFString, 1, nil) else { return (nil, "could not encode") }
    CGImageDestinationAddImage(dest, cg, [kCGImageDestinationLossyCompressionQuality: 0.85] as CFDictionary)
    guard CGImageDestinationFinalize(dest) else { return (nil, "could not encode") }
    return (out as Data, nil)
}

func reply(_ header: [String: Any], _ body: Data?) {
    let h = try! JSONSerialization.data(withJSONObject: header)
    var n = UInt32(h.count).littleEndian
    var msg = Data(bytes: &n, count: 4)
    msg.append(h)
    if let b = body { msg.append(b) }
    FileHandle.standardOutput.write(msg)
}

while let line = readLine(strippingNewline: true) {
    guard let data = line.data(using: .utf8),
          let req = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { continue }
    let id = req["id"] ?? 0
    let (jpeg, err) = autoreleasepool { develop(req) }
    if let j = jpeg {
        var h: [String: Any] = ["id": id, "ok": true, "len": j.count]
        if let (t, ti) = asShot { h["as_shot"] = ["temperature": t, "tint": ti] }
        reply(h, j)
    } else {
        reply(["id": id, "ok": false, "error": err ?? "failed", "len": 0], nil)
    }
}
