import SwiftUI
import AppKit

struct Login: Encodable { let id, password: String }
struct WorldRequest: Encodable {
    let login: Login
    let name, world: String
    let zone: Int
    let check: Bool
}
struct CharacterRow: Decodable {
    let name, world, reason: String
    let level, job, zone: Int
    var jobName: String {
        let jobs = ["—","WAR","MNK","WHM","BLM","RDM","THF","PLD","DRK","BST","BRD","RNG","SAM","NIN","DRG","SMN","BLU","COR","PUP","DNC","SCH","GEO","RUN"]
        return jobs.indices.contains(job) ? jobs[job] : "Job \(job)"
    }
}
struct Reply: Decodable { let rows: [CharacterRow]?; let error, message: String? }

@main
struct Crystal: App {
    var body: some Scene {
        Window("Vana Crystal World", id:"crystal") {
            Roster().frame(width: 540, height: 590)
        }.windowResizability(.contentSize)
    }
}

struct Roster: View {
    @State private var id = ""
    @State private var password = ""
    @State private var rows: [CharacterRow]?
    @State private var selection: Int?
    @State private var message = ""
    @State private var worker: Process?
    @FocusState private var typingID: Bool

    @State private var tested = false

    func signIn() { launch(check:nil) }

    func launch(check: Bool?) {
        guard worker == nil, let binary = Bundle.main.url(forAuxiliaryExecutable:"vana-client") else { return }
        let config = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/Vana Crystal World/config.json")
        let login = Login(id:id,password:password)
        password = ""
        let data: Data
        do {
            if let check {
                guard let i = selection, let list = rows, list.indices.contains(i), check || tested,
                      FileManager.default.fileExists(atPath:config.path) else {
                    message = "Check your selection and the local game configuration."
                    return
                }
                let row = list[i]
                data = try JSONEncoder().encode(WorldRequest(login:login,name:row.name,world:row.world,zone:row.zone,check:check))
            } else {
                data = try JSONEncoder().encode(login)
            }
        } catch { message = "Unable to prepare sign-in."; return }
        message = ""
        let p = Process()
        p.executableURL = binary
        p.arguments = [check == nil ? "crystal-roster" : "crystal-world"]
        p.environment = ProcessInfo.processInfo.environment.merging([
            "FFXI_CONFIG":config.path, "FFXI_NO_MODS":"1", "FFXI_FRAME_LIMIT":"60"
        ]) { _, value in value }
        let input = Pipe(), output = Pipe()
        p.standardInput = input
        p.standardOutput = output
        p.standardError = FileHandle.nullDevice
        p.terminationHandler = { proc in
            let result = output.fileHandleForReading.readDataToEndOfFile().split(separator:10).last
                .flatMap { try? JSONDecoder().decode(Reply.self,from:Data($0)) }
            DispatchQueue.main.async {
                guard worker === proc else { return }
                worker = nil
                if let check {
                    let ok = result?.message == "World rendered and Crystal confirmed logout." && proc.terminationStatus == 0
                    tested = ok && check
                    message = ok ? (result?.message ?? "") : (result?.error ?? "No logout confirmation. Check Crystal before reconnecting.")
                    if !tested { rows = nil; selection = nil }
                    return
                }
                rows = result?.rows
                message = result?.error ?? (rows == nil ? "Vana stopped before receiving the roster." : "")
            }
        }
        do {
            worker = p
            try p.run()
            try input.fileHandleForWriting.write(contentsOf:data)
            try input.fileHandleForWriting.close()
            guard check == nil else { return }
            DispatchQueue.main.asyncAfter(deadline:.now()+60) {
                if worker === p && p.isRunning {
                    worker = nil
                    p.terminate()
                    message = "Crystal did not respond within a minute. Check the server dashboard."
                }
            }
        } catch {
            if check == nil && p.isRunning { p.terminate() }
            worker = nil
            message = "Could not start the local sign-in process."
        }
    }

    var body: some View {
        VStack(alignment:.leading, spacing:18) {
            HStack(spacing:14) {
                Image(systemName:"diamond.inset.filled").font(.system(size:34)).foregroundStyle(.teal)
                VStack(alignment:.leading,spacing:3) {
                    Text("Project Crystal").font(.title.bold())
                    Text("Vana Client   /   This Mac").foregroundStyle(.secondary)
                }
                Spacer()
                if rows != nil && worker == nil {
                    Button("Clear roster") { rows = nil; selection = nil; id = ""; password = ""; message = ""; tested = false; typingID = true }
                }
            }
            Divider()
            if let list = rows {
                Text("Choose a character").font(.title2.weight(.semibold))
                if list.isEmpty {
                    Text("No named characters were returned for this account.")
                }
                ScrollView {
                    VStack(spacing:8) {
                        ForEach(list.indices,id: \.self) { i in
                            let r = list[i]
                            Button {
                                selection = i; tested = false; password = ""; message = ""
                            } label: {
                                HStack {
                                    Image(systemName: selection == i ? "checkmark.circle.fill" : "circle")
                                        .foregroundStyle(selection == i ? Color.teal : Color.secondary)
                                    VStack(alignment:.leading,spacing:3) {
                                        Text(r.name).font(.headline)
                                        Text(r.world + "   ·   Zone \(r.zone)").foregroundStyle(.secondary)
                                    }
                                    Spacer()
                                    if !r.reason.isEmpty { Text(r.reason).font(.caption) }
                                    Text("\(r.jobName)  Lv. \(r.level)").monospacedDigit()
                                }.padding(12).background(selection == i ? Color.teal.opacity(0.16) : Color.secondary.opacity(0.08),in:RoundedRectangle(cornerRadius:10))
                            }.buttonStyle(.plain).disabled(worker != nil || !r.reason.isEmpty)
                        }
                    }
                }
                if worker != nil {
                    HStack {
                        ProgressView().controlSize(.small)
                        Text(tested ? "Use /logout before switching to PS2." : "Stay still. Wait for the logout countdown and keep both windows open.")
                    }
                } else {
                    if !message.isEmpty { Text(message).foregroundStyle(tested ? Color.teal : Color.orange) }
                    Text(tested ? "Use /logout before switching to PS2. Refresh the roster if you change zones." :
                        "The live test can save progress. Stay still and keep both windows open. Vana will request logout automatically.")
                        .foregroundStyle(.secondary).fixedSize(horizontal:false,vertical:true)
                    SecureField("Re-enter Crystal password",text:$password).textFieldStyle(.roundedBorder)
                        .controlSize(.large).disabled(selection == nil)
                    HStack {
                        Label("Password isn’t saved",systemImage:"lock").foregroundStyle(.secondary)
                        Spacer()
                        Button(tested ? "Play" : "Test entry") { launch(check: !tested) }
                            .controlSize(.large).buttonStyle(.borderedProminent).disabled(selection == nil || password.isEmpty)
                    }
                }
            } else {
                Text("Sign in to view your characters").font(.title2.weight(.semibold))
                Text("Use your local Crystal PlayOnline account. Sign out on PS2 first. Signing in updates presence and can disconnect another session.")
                    .fixedSize(horizontal:false,vertical:true).foregroundStyle(.secondary)
                VStack(alignment:.leading, spacing:9) {
                    Text("PlayOnline ID").font(.headline)
                    TextField("8 characters",text:$id).focused($typingID)
                    Text("Crystal password").font(.headline).padding(.top,4)
                    SecureField("Local account password",text:$password)
                }.textFieldStyle(.roundedBorder).controlSize(.large).disabled(worker != nil)
                if !message.isEmpty { Text(message).foregroundStyle(.orange).fixedSize(horizontal:false,vertical:true) }
                Spacer(minLength:0)
                HStack {
                    if let p = worker {
                        ProgressView().controlSize(.small)
                        Text("Requesting roster…")
                        Spacer()
                        Button("Cancel") { worker = nil; if p.isRunning { p.terminate() } }
                    } else {
                        Label("Password isn’t saved",systemImage:"lock").foregroundStyle(.secondary)
                        Spacer()
                        Button("View characters",action:signIn).keyboardShortcut(.defaultAction)
                            .controlSize(.large).disabled(id.trimmingCharacters(in:.whitespaces).count != 8 || password.isEmpty)
                    }
                }
            }
        }.padding(32).onAppear { typingID = true; NSApp.activate(ignoringOtherApps:true) }
            .onDisappear { if rows == nil, let p = worker, p.isRunning { p.terminate() }; worker = nil; password = ""; rows = nil; id = ""; selection = nil }
    }
}
