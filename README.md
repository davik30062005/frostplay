# FrostPlay

Mở game thì các app khác **đóng băng**, tắt game thì chúng chạy tiếp như cũ. Ý tưởng giống SteamOS và máy PlayStation: khi chơi, CPU và RAM dành cho game. Viết bằng Rust, chạy nền, không có cửa sổ.

## Nó làm gì

Khi thấy một game vừa mở:

1. **Tạm dừng** các app đang chạy dưới tài khoản của bạn và trả phần RAM chúng đang giữ. App không bị tắt, nội dung đang làm dở vẫn còn.
2. **Chạy tiết kiệm** (EcoQoS) những app cần sống tiếp, như Discord hay trình tải.
3. **Dừng vài service** của Windows (Windows Update, BITS, Search, SysMain) và dọn bộ nhớ đệm.

Game tắt được 8 giây thì mọi thứ được trả lại và RAM được dọn thêm một lần.

- Tự tìm game trong **Steam** và **Riot Client**, quét lại mỗi 30 giây nên game vừa cài cũng nhận ra. Có sẵn thư mục Epic Games và Xbox, thêm thư mục khác được.
- **`Ctrl` + `Alt` + `F`** khi đang chơi: rã đông, bấm lần nữa để đóng băng lại.
- Không đụng tới: game và launcher của nó, mọi thứ trong `C:\Windows`, tiến trình của tài khoản khác, và các app ghi trong cấu hình.

RAM lấy lại được nhiều hay ít tuỳ số app đang mở. Nếu máy gần như không chạy gì khác thì sẽ không thấy khác biệt.

## Cài đặt

Cần Windows 11 hoặc Windows 10 64-bit.

Vào mục **Releases**, tải **`FrostPlay-Setup-….exe`** rồi mở. Windows sẽ hỏi quyền quản trị. FrostPlay được cài vào `C:\Program Files\FrostPlay` và tự chạy mỗi khi bạn đăng nhập, qua Task Scheduler.

Cài xong, hãy **xem lại cấu hình** (bộ cài mở sẵn cho bạn, sau này vào menu Start, mục **Cấu hình FrostPlay**): thêm app bạn muốn vẫn chạy khi chơi vào `exceptions`, và phần mềm quạt, chuột, bàn phím vào `protected`.

Cài đè bản mới thì cấu hình đã sửa vẫn được giữ. Gỡ trong **Settings > Apps** của Windows: mọi app đang đóng băng được trả lại trước khi gỡ.

### Cách khác: dùng file zip

Tải file zip, giải nén, sửa `frostplay.toml` rồi mở PowerShell trong thư mục đó và chạy:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

Gỡ cài đặt:

```powershell
powershell -ExecutionPolicy Bypass -File "C:\Program Files\FrostPlay\install.ps1" -Uninstall
```

File exe chưa có chữ ký số nên SmartScreen có thể hiện cảnh báo.

## Lệnh

Xem trước trên máy bạn mà chưa đóng băng gì:

| Lệnh | Tác dụng |
|---|---|
| `frostplay list` | Game tìm thấy |
| `frostplay plan` | App nào sẽ bị đóng băng hoặc chạy tiết kiệm |
| `frostplay thaw` | Rã đông tất cả ngay |

Nhật ký nằm ở `frostplay.log` cạnh file exe.

## Cấu hình

`frostplay.toml` có chú thích cho từng mục. Sau khi cài, file đang dùng là bản trong `C:\Program Files\FrostPlay`. Mở nó bằng mục **Cấu hình FrostPlay** trong menu Start: lưu file rồi bấm OK, FrostPlay kiểm tra lỗi và áp dụng ngay.

## Nếu có sự cố

- Danh sách app được ghi xuống đĩa **trước** khi đóng băng. FrostPlay có hai tiến trình canh nhau, một cái chết thì cái còn lại trả lại mọi thứ.
- Windows sắp tắt hoặc đăng xuất thì các app được rã đông ngay để kịp lưu.
- App đang tải file hoặc giữ kết nối mạng có thể mất kết nối khi bị đóng băng lâu. Hãy đưa chúng vào `eco` hoặc `exceptions`.

## Anti-cheat

FrostPlay không đọc hay sửa bộ nhớ của game, không chèn gì vào game và bỏ qua các tiến trình anti-cheat phổ biến. Dù vậy, đây là dự án không chính thức và không có cam kết nào từ nhà phát hành game, bạn tự chịu trách nhiệm khi dùng.

## Tự build

```
cargo test
cargo build --release
```

Chép `frostplay.exe` và `frostplayd.exe` trong `target\release` ra cạnh `install.ps1` và `frostplay.toml` rồi chạy `install.ps1`. Tạo bộ cài bằng [Inno Setup](https://jrsoftware.org/isinfo.php): `ISCC.exe installer\setup.iss`, kết quả nằm trong `dist`. Cần Rust 1.89 trở lên (toolchain MSVC).

---

## English summary

FrostPlay suspends your other apps while a game is running and resumes them when it closes, so CPU and RAM go to the game. It finds Steam and Riot games automatically (plus any folders you add), keeps chosen apps running, puts others in EcoQoS, and pauses a few Windows services. The list of frozen processes is written to disk first, and two processes watch each other, so everything is resumed even if one is killed. Run the setup program (needs admin), or edit `frostplay.toml` and run `install.ps1` from the zip. `Ctrl+Alt+F` toggles freezing during a game; `frostplay plan` previews what would be frozen. It does not read, modify or inject into games. Use at your own risk.
