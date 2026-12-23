// The macOS half of the README recordings: ScreenCaptureKit captures of the desktop's wallpaper
// and Scoria's own windows and nothing else, so other windows, even ones in front, the menu bar,
// the Dock and the desktop's icons stay out. The window is the real one, title bar buttons and
// shadow included. Built by record-mac.sh: swiftc -O scap.swift -o scap.
//
//   scap where <pid>                               the main window's frame, as JSON, in points
//   scap shot <pid> <x> <y> <w> <h> <out.png>      one still of that region of the display, 2x
//   scap film <pid> <x> <y> <w> <h> <out.mov>      film the region until stdin closes;
//                                                  prints {"p0": s}, the host time of frame 0
//   scap size <pid> <x> <y> <w> <h>                place the window (Accessibility)
//   scap front <pid>                               make Scoria the active app, its window key, so
//                                                  the title bar buttons are in colour (Accessibility)
//   scap sizes <pid>                               the same for every "x y w h" line on stdin,
//                                                  answering "ok" to each: a resize gesture
//
// Needs Screen Recording for the terminal it runs from; `size` also needs Accessibility.
import AVFoundation
import AppKit
import ApplicationServices
import CoreMedia
import Foundation
import ScreenCaptureKit
import UniformTypeIdentifiers

func fail(_ msg: String) -> Never {
    FileHandle.standardError.write((msg + "\n").data(using: .utf8)!)
    exit(1)
}

func sync<T>(_ body: @escaping () async throws -> T) -> T {
    let sem = DispatchSemaphore(value: 0)
    var out: Result<T, Error>!
    Task {
        do { out = .success(try await body()) } catch { out = .failure(error) }
        sem.signal()
    }
    sem.wait()
    switch out! {
    case .success(let v): return v
    case .failure(let e): fail("scap: \(e.localizedDescription)")
    }
}

/// The display Scoria is on, the wallpaper and Scoria: what every capture shows.
func filter(pid: pid_t) -> (SCContentFilter, SCDisplay, SCWindow) {
    let content = sync { try await SCShareableContent.excludingDesktopWindows(false, onScreenWindowsOnly: true) }
    let mine = content.windows.filter { $0.owningApplication?.processID == pid && $0.windowLayer == 0 }
    guard !content.displays.isEmpty else { fail("scap: no display to capture: is the Mac locked or asleep?") }
    guard let main = mine.max(by: { $0.frame.width * $0.frame.height < $1.frame.width * $1.frame.height }) else {
        fail("scap: no window of pid \(pid) on screen")
    }
    let display = content.displays.first { $0.frame.contains(CGPoint(x: main.frame.midX, y: main.frame.midY)) }
        ?? content.displays[0]
    let wallpaperOwners = Set(content.windows.filter { $0.title == "Wallpaper" }.compactMap { $0.owningApplication?.processID })
    let apps = content.applications.filter { $0.processID == pid || wallpaperOwners.contains($0.processID) }
    // The wallpaper's owner (WindowManager) has other windows (Stage Manager's strip): leave them out.
    let others = content.windows.filter {
        guard let p = $0.owningApplication?.processID else { return false }
        return wallpaperOwners.contains(p) && $0.title != "Wallpaper"
    }
    return (SCContentFilter(display: display, including: apps, exceptingWindows: others), display, main)
}

func config(_ r: CGRect, display: SCDisplay) -> SCStreamConfiguration {
    let c = SCStreamConfiguration()
    // The region in the display's own points; the output is twice that, the Retina backing scale.
    c.sourceRect = CGRect(x: r.minX - display.frame.minX, y: r.minY - display.frame.minY, width: r.width, height: r.height)
    c.width = Int(r.width * 2)
    c.height = Int(r.height * 2)
    c.showsCursor = false                       // compose_live.py draws the pointer the clip moved
    c.colorSpaceName = CGColorSpace.sRGB
    c.pixelFormat = kCVPixelFormatType_32BGRA
    if #available(macOS 14.0, *) { c.ignoreShadowsDisplay = false }
    return c
}

func rect(_ a: ArraySlice<String>) -> CGRect {
    let v = a.map { s -> Double in guard let d = Double(s) else { fail("scap: not a number: \(s)") }; return d }
    guard v.count == 4 else { fail("scap: want x y w h") }
    return CGRect(x: v[0], y: v[1], width: v[2], height: v[3])
}

final class Film: NSObject, SCStreamOutput {
    let writer: AVAssetWriter
    let input: AVAssetWriterInput
    let adaptor: AVAssetWriterInputPixelBufferAdaptor
    var p0: CMTime? = nil
    var last: CVPixelBuffer? = nil
    var lastTime = CMTime.zero
    let q = DispatchQueue(label: "film")

    init(out: URL, w: Int, h: Int) {
        try? FileManager.default.removeItem(at: out)
        writer = try! AVAssetWriter(outputURL: out, fileType: .mov)
        input = AVAssetWriterInput(mediaType: .video, outputSettings: [
            // HEVC at a high quality: ProRes at this size runs to gigabytes a minute, and the GIF
            // the film becomes keeps 256 colours of it anyway.
            AVVideoCodecKey: AVVideoCodecType.hevc, AVVideoWidthKey: w, AVVideoHeightKey: h,
            AVVideoCompressionPropertiesKey: [AVVideoQualityKey: 0.9],
        ])
        input.expectsMediaDataInRealTime = true
        adaptor = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: input, sourcePixelBufferAttributes: nil)
        writer.add(input)
        writer.startWriting()
    }

    func stream(_ s: SCStream, didOutputSampleBuffer sb: CMSampleBuffer, of type: SCStreamOutputType) {
        guard type == .screen, let buf = sb.imageBuffer else { return }
        // Only frames that show something new: the film, like wf-recorder's, is damage only.
        guard let att = (CMSampleBufferGetSampleAttachmentsArray(sb, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]])?.first,
              let raw = att[.status] as? Int, SCFrameStatus(rawValue: raw) == .complete else { return }
        let t = sb.presentationTimeStamp
        if p0 == nil { p0 = t; writer.startSession(atSourceTime: t) }
        if input.isReadyForMoreMediaData, t > lastTime || last == nil {
            adaptor.append(buf, withPresentationTime: t)
            last = buf; lastTime = t
        }
    }

    func finish(at host: CMTime) {
        q.sync {
            // Hold the last picture to the moment the film was stopped.
            if let b = last, host > lastTime, input.isReadyForMoreMediaData { adaptor.append(b, withPresentationTime: host) }
            input.markAsFinished()
            let sem = DispatchSemaphore(value: 0)
            writer.finishWriting { sem.signal() }
            sem.wait()
        }
    }
}

let args = CommandLine.arguments
guard args.count >= 3, let pid = pid_t(args[2]) else {
    fail("usage: scap where|shot|film|size <pid> ...")
}
_ = NSApplication.shared                        // a CoreGraphics connection for ScreenCaptureKit

switch args[1] {
case "where":
    let (_, display, main) = filter(pid: pid)
    print("{\"x\": \(main.frame.minX), \"y\": \(main.frame.minY), \"w\": \(main.frame.width), \"h\": \(main.frame.height), "
        + "\"display\": [\(display.frame.minX), \(display.frame.minY), \(display.frame.width), \(display.frame.height)]}")

case "shot":
    guard args.count == 8 else { fail("usage: scap shot <pid> x y w h out.png") }
    let r = rect(args[3..<7])
    let (f, display, _) = filter(pid: pid)
    let img = sync { try await SCScreenshotManager.captureImage(contentFilter: f, configuration: config(r, display: display)) }
    let url = URL(fileURLWithPath: args[7]) as CFURL
    guard let dest = CGImageDestinationCreateWithURL(url, UTType.png.identifier as CFString, 1, nil) else { fail("scap: cannot write \(args[7])") }
    CGImageDestinationAddImage(dest, img, nil)
    guard CGImageDestinationFinalize(dest) else { fail("scap: cannot write \(args[7])") }

case "film":
    guard args.count == 8 else { fail("usage: scap film <pid> x y w h out.mov") }
    let r = rect(args[3..<7])
    let (f, display, _) = filter(pid: pid)
    let c = config(r, display: display)
    c.minimumFrameInterval = CMTime(value: 1, timescale: 30)   // compose_live.py takes 20 a second
    c.queueDepth = 8
    let film = Film(out: URL(fileURLWithPath: args[7]), w: c.width, h: c.height)
    let stream = SCStream(filter: f, configuration: c, delegate: nil)
    try! stream.addStreamOutput(film, type: .screen, sampleHandlerQueue: film.q)
    sync { try await stream.startCapture() }
    print("{\"started\": true}"); fflush(stdout)
    var stopping = false
    let stop: () -> Void = {
        if stopping { return }
        stopping = true
        let host = CMClockGetTime(CMClockGetHostTimeClock())
        sync { try await stream.stopCapture() }
        film.finish(at: host)
        let p0 = film.p0.map { CMTimeGetSeconds($0) } ?? -1
        print("{\"p0\": \(p0)}"); fflush(stdout)
        exit(film.writer.status == .completed ? 0 : 1)
    }
    // The film stops when stdin closes, which is also what happens when the clip driving it dies.
    let ctl = DispatchQueue(label: "stop")
    Thread {
        _ = FileHandle.standardInput.readDataToEndOfFile()
        ctl.async(execute: stop)
    }.start()
    // A film nobody stops ends by itself rather than fill the disk.
    ctl.asyncAfter(deadline: .now() + 180, execute: stop)
    dispatchMain()

case "size", "sizes":
    guard args.count == (args[1] == "size" ? 7 : 3) else { fail("usage: scap size <pid> x y w h | scap sizes <pid>") }
    guard AXIsProcessTrusted() else { fail("scap: no Accessibility access: grant it to the terminal in System Settings") }
    let app = AXUIElementCreateApplication(pid)
    var value: CFTypeRef?
    AXUIElementCopyAttributeValue(app, kAXWindowsAttribute as CFString, &value)
    guard let wins = value as? [AXUIElement], !wins.isEmpty else { fail("scap: no AX window for pid \(pid)") }
    // The main window is the largest; a popout is smaller.
    let win = wins.max { a, b in
        func area(_ w: AXUIElement) -> CGFloat {
            var v: CFTypeRef?; var s = CGSize.zero
            AXUIElementCopyAttributeValue(w, kAXSizeAttribute as CFString, &v)
            if let v { AXValueGetValue(v as! AXValue, .cgSize, &s) }
            return s.width * s.height
        }
        return area(a) < area(b)
    }!
    func place(_ r: CGRect) {
        var origin = r.origin, size = r.size
        AXUIElementSetAttributeValue(win, kAXPositionAttribute as CFString, AXValueCreate(.cgPoint, &origin)!)
        AXUIElementSetAttributeValue(win, kAXSizeAttribute as CFString, AXValueCreate(.cgSize, &size)!)
    }
    if args[1] == "size" {
        place(rect(args[3..<7]))
    } else {
        while let line = readLine() {
            place(rect(ArraySlice(line.split(separator: " ").map(String.init))))
            print("ok"); fflush(stdout)
        }
    }

case "front":
    guard AXIsProcessTrusted() else { fail("scap: no Accessibility access: grant it to the terminal in System Settings") }
    let app = AXUIElementCreateApplication(pid)
    AXUIElementSetAttributeValue(app, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
    var value: CFTypeRef?
    AXUIElementCopyAttributeValue(app, kAXWindowsAttribute as CFString, &value)
    for w in (value as? [AXUIElement]) ?? [] {
        AXUIElementPerformAction(w, kAXRaiseAction as CFString)
        AXUIElementSetAttributeValue(w, kAXMainAttribute as CFString, kCFBooleanTrue)
        break
    }

default:
    fail("scap: unknown verb \(args[1])")
}
