// Cullinator decode helper: turns any photo macOS can read (HEIC, and raws without a usable
// embedded preview) into a JPEG, with Apple ImageIO. Long-lived: one JSON request per line on
// stdin, {"id","path","long"}; each reply on stdout is a 4-byte little-endian header length, the
// header JSON {"id","ok","error"?,"width","height","orientation","len"}, then `len` bytes of JPEG.
//
// The JPEG holds the photo's stored pixels, NOT turned upright: "orientation" (EXIF 1-8) says how
// to turn them, exactly like a camera's embedded preview, so Cullinator treats both the same way.
// Its long side is at most "long" (0 = full size); "width" and "height" are the full stored size.
// Colours are converted to sRGB. Reads photos only; never writes a file.
import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let srgb = CGColorSpace(name: CGColorSpace.sRGB)!

func num(_ d: [String: Any], _ k: String) -> Int { (d[k] as? NSNumber)?.intValue ?? 0 }

func decode(_ req: [String: Any]) -> (Data?, [String: Any], String?) {
    guard let path = req["path"] as? String else { return (nil, [:], "no path") }
    let long = num(req, "long")
    let url = URL(fileURLWithPath: path) as CFURL
    guard let src = CGImageSourceCreateWithURL(url, [kCGImageSourceShouldCache: false] as CFDictionary), CGImageSourceGetCount(src) > 0
    else { return (nil, [:], "macOS cannot read this file") }
    let index = CGImageSourceGetPrimaryImageIndex(src)
    let props = CGImageSourceCopyPropertiesAtIndex(src, index, nil) as? [String: Any] ?? [:]
    let orientation = max(1, num(props, kCGImagePropertyOrientation as String))
    // Decoding lazily and drawing at the size wanted measured faster than ImageIO's thumbnail
    // call for small sizes, and the same for large ones.
    guard let img = CGImageSourceCreateImageAtIndex(src, index, nil), img.width > 0, img.height > 0
    else { return (nil, [:], "macOS could not decode this photo") }
    let native = max(img.width, img.height)
    let scale = long > 0 && long < native ? Double(long) / Double(native) : 1
    let (tw, th) = (max(1, Int((Double(img.width) * scale).rounded())), max(1, Int((Double(img.height) * scale).rounded())))
    // Draw into sRGB: phone photos are often Display P3 or HDR, and the JPEG decoder on the other
    // side ignores colour profiles.
    guard let ctx = CGContext(data: nil, width: tw, height: th, bitsPerComponent: 8, bytesPerRow: 0, space: srgb,
                              bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
    else { return (nil, [:], "could not draw the photo") }
    ctx.interpolationQuality = .high
    ctx.draw(img, in: CGRect(x: 0, y: 0, width: tw, height: th))
    guard let flat = ctx.makeImage() else { return (nil, [:], "could not draw the photo") }
    let out = NSMutableData()
    guard let dest = CGImageDestinationCreateWithData(out as CFMutableData, UTType.jpeg.identifier as CFString, 1, nil) else { return (nil, [:], "could not encode") }
    CGImageDestinationAddImage(dest, flat, [kCGImageDestinationLossyCompressionQuality: 0.9] as CFDictionary)
    guard CGImageDestinationFinalize(dest) else { return (nil, [:], "could not encode") }
    // The decoded image's own size: for a raw it can differ from the size the file states.
    return (out as Data, ["width": img.width, "height": img.height, "orientation": orientation], nil)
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
    let (jpeg, info, err) = autoreleasepool { decode(req) }
    if let j = jpeg {
        var h = info
        h["id"] = id; h["ok"] = true; h["len"] = j.count
        reply(h, j)
    } else {
        reply(["id": id, "ok": false, "error": err ?? "failed", "len": 0], nil)
    }
}
