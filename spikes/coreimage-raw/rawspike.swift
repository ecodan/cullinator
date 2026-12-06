// Throwaway spike: how fast and how good is Apple's Core Image RAW develop on a real NEF?
// Build: swiftc -O rawspike.swift -o rawspike
// Run:   ./rawspike <raw file> <out dir>
// Reads the raw only; writes JPEGs to <out dir>.
import CoreImage
import Foundation
import ImageIO
import UniformTypeIdentifiers

func now() -> Double { Double(DispatchTime.now().uptimeNanoseconds) / 1e6 }
func ms(_ t: Double) -> String { String(format: "%7.1f ms", now() - t) }

func rssMB() -> Double {
    var info = mach_task_basic_info()
    var count = mach_msg_type_number_t(MemoryLayout<mach_task_basic_info>.size / MemoryLayout<natural_t>.size)
    let kr = withUnsafeMutablePointer(to: &info) {
        $0.withMemoryRebound(to: integer_t.self, capacity: Int(count)) { task_info(mach_task_self_, task_flavor_t(MACH_TASK_BASIC_INFO), $0, &count) }
    }
    return kr == KERN_SUCCESS ? Double(info.resident_size_max) / 1_048_576 : -1
}

let args = CommandLine.arguments
guard args.count == 3 else { print("usage: rawspike <raw> <outdir>"); exit(2) }
let url = URL(fileURLWithPath: args[1])
let out = URL(fileURLWithPath: args[2])
try? FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)

let ctx = CIContext(options: [.cacheIntermediates: false, .workingColorSpace: CGColorSpace(name: CGColorSpace.extendedLinearSRGB)!])
let srgb = CGColorSpace(name: CGColorSpace.sRGB)!

/// Render to a CGImage (forces the whole pipeline to run on the GPU and come back).
/// Pixels are drawn into our own buffer, so the timing includes all the work.
func render(_ img: CIImage) -> CGImage {
    let w = Int(img.extent.width.rounded()), h = Int(img.extent.height.rounded())
    let rowBytes = w * 4
    let data = NSMutableData(length: rowBytes * h)!
    ctx.render(img, toBitmap: data.mutableBytes, rowBytes: rowBytes, bounds: img.extent, format: .RGBA8, colorSpace: srgb)
    let provider = CGDataProvider(data: data)!
    return CGImage(width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: rowBytes, space: srgb,
                   bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.premultipliedLast.rawValue), provider: provider,
                   decode: nil, shouldInterpolate: false, intent: .defaultIntent)!
}

func writeJPEG(_ cg: CGImage, _ name: String) {
    let dest = CGImageDestinationCreateWithURL(out.appendingPathComponent(name) as CFURL, UTType.jpeg.identifier as CFString, 1, nil)!
    CGImageDestinationAddImage(dest, cg, [kCGImageDestinationLossyCompressionQuality: 0.9] as CFDictionary)
    CGImageDestinationFinalize(dest)
}

/// Scale so the long edge is `long` pixels.
func scale(for f: CIRAWFilter, long: Double) -> Float {
    let n = f.nativeSize
    return Float(min(1.0, long / Double(max(n.width, n.height))))
}

// 1. Open and describe.
var t = now()
guard let raw = CIRAWFilter(imageURL: url) else { print("Core Image cannot open this raw"); exit(1) }
print("open                \(ms(t))")
let props = CGImageSourceCopyPropertiesAtIndex(CGImageSourceCreateWithURL(url as CFURL, nil)!, 0, nil) as? [String: Any]
let tiff = props?[kCGImagePropertyTIFFDictionary as String] as? [String: Any]
print("camera              \(tiff?[kCGImagePropertyTIFFModel as String] ?? "?")")
print("native size         \(Int(raw.nativeSize.width)) x \(Int(raw.nativeSize.height))")
print("Apple camera list   \(CIRAWFilter.supportedCameraModels.count) models")
print("as shot             temp \(raw.neutralTemperature) K, tint \(raw.neutralTint), exposure \(raw.exposure), boost \(raw.boostAmount)")
print("controls            lensCorrection=\(raw.isLensCorrectionSupported) NR=\(raw.isLuminanceNoiseReductionSupported) localTone=\(raw.isLocalToneMapSupported) highlights=\(raw.isHighlightRecoverySupported)")

// 2. Full-size default develop (what an export would cost).
t = now()
let full0 = render(raw.outputImage!)
print("full develop        \(ms(t))   (first: includes decode + demosaic)")
t = now()
_ = render(raw.outputImage!)
print("full develop again  \(ms(t))")
writeJPEG(full0, "1-full-as-shot.jpg")

// 3. Screen-size preview, as the edit panel would show it.
for long in [2560.0, 1280.0] {
    raw.scaleFactor = scale(for: raw, long: long)
    raw.isDraftModeEnabled = false
    t = now(); _ = render(raw.outputImage!); let first = ms(t)
    t = now(); _ = render(raw.outputImage!)
    print("preview \(Int(long)) px      first \(first), again \(ms(t))")
}

// 4. Drag sliders: change exposure and white balance, re-render each time at 2560 and 1280.
for long in [2560.0, 1280.0] {
    for draft in [false, true] {
        raw.scaleFactor = scale(for: raw, long: long)
        raw.isDraftModeEnabled = draft
        _ = render(raw.outputImage!)  // warm
        var times: [Double] = []
        let baseTemp = raw.neutralTemperature
        for i in 0..<20 {
            raw.exposure = Float(i % 10) * 0.15 - 0.6
            raw.neutralTemperature = baseTemp + Float(i % 7) * 150 - 450
            let s = now(); _ = render(raw.outputImage!); times.append(now() - s)
        }
        times.sort()
        print(String(format: "slider %4d px draft=%@   median %6.1f ms, worst %6.1f ms", Int(long), draft ? "yes" : "no ", times[times.count / 2], times.last!))
        raw.exposure = 0
        raw.neutralTemperature = baseTemp
    }
}
raw.isDraftModeEnabled = false

// 5. A typical edit at full size: +0.7 EV, warmer, highlights down/shadows up, saturation, rotate 1.5°, crop 4:5.
raw.scaleFactor = 1
raw.exposure = 0.7
raw.neutralTemperature += 400
if raw.isHighlightRecoverySupported { raw.isHighlightRecoveryEnabled = true }
var img = raw.outputImage!
img = img.applyingFilter("CIHighlightShadowAdjust", parameters: ["inputHighlightAmount": 0.7, "inputShadowAmount": 0.4])
img = img.applyingFilter("CIVibrance", parameters: ["inputAmount": 0.3])
img = img.applyingFilter("CIColorControls", parameters: ["inputSaturation": 1.05, "inputContrast": 1.05])
let angle = 1.5 * Double.pi / 180
img = img.transformed(by: CGAffineTransform(rotationAngle: angle))
let e = img.extent
let h = e.height * 0.8, w = h * 4 / 5
img = img.cropped(to: CGRect(x: e.midX - w / 2, y: e.midY - h / 2, width: w, height: h))
t = now()
let edited = render(img)
print("full edit render    \(ms(t))   (\(edited.width) x \(edited.height))")
t = now()
writeJPEG(edited, "2-full-edited.jpg")
print("JPEG encode+write   \(ms(t))")

// Same edit at 2560 px, as the panel would show it while dragging.
raw.scaleFactor = scale(for: raw, long: 2560)
var p = raw.outputImage!
p = p.applyingFilter("CIHighlightShadowAdjust", parameters: ["inputHighlightAmount": 0.7, "inputShadowAmount": 0.4])
p = p.applyingFilter("CIVibrance", parameters: ["inputAmount": 0.3])
p = p.transformed(by: CGAffineTransform(rotationAngle: angle))
t = now(); let pc = render(p)
print("2560 edit render    \(ms(t))")
writeJPEG(pc, "3-preview-edited.jpg")

print(String(format: "peak memory         %.0f MB", rssMB()))
