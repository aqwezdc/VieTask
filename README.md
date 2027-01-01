# VieTask

Trình quản lý tác vụ tiếng Việt cho Windows 10/11 (64-bit), được chỉnh sửa từ [Argus](https://github.com/Ray-lea/Argus) 0.10.1.

VieTask không do nhóm phát triển Argus phát hành. Nếu gặp lỗi, đừng báo cho dự án Argus. README gốc nằm ở [README.argus.md](README.argus.md).

## Khác gì so với Argus

Những thay đổi dưới đây được thực hiện vào tháng 1/2027:

- **Tiếng Việt** cho toàn bộ giao diện, hộp thoại và trình cài đặt, là ngôn ngữ mặc định. Có thể chuyển sang tiếng Anh.
- **Giải thích tiến trình** bằng tiếng Việt cho 203 chương trình thường gặp, kèm lời khuyên có nên kết thúc hay không ([danh sách](resources/known-programs.json)).
- **Nhắc chương trình đáng ngờ**: giả tên Windows, giả tài liệu, tệp bị sửa sau khi ký. Chỉ nêu lý do, không tự kết thúc và không thay thế phần mềm diệt virus. Tắt được trong Cài đặt → Dấu hiệu bên cạnh tên.
- **Chế độ chơi game**: giảm ưu tiên CPU của các ứng dụng nền bạn chọn, trả lại như cũ khi tắt hoặc thoát. Có thể chọn để nó tự bật khi vào game và tự tắt khi game đóng. Ứng dụng đang phát tiếng hoặc dùng mic (nhạc, cuộc gọi) được chừa ra; không đụng tới tiến trình Windows, bộ gõ và phần mềm chống gian lận.
- **Làm mượt Windows**: cuộn chuột mượt ở mọi ứng dụng, và trên Windows 10 có thêm thanh tác vụ trong suốt, kính mờ hoặc đổi màu, icon ra giữa; có cả gợn sóng khi bấm chuột. Mặc định tắt. Phần này chạy thành một tiến trình riêng (`argus.exe --smooth`), không chèn gì vào Explorer hay ứng dụng khác, và trả mọi thứ về như cũ khi thoát. Khi có game cần phần mềm chống gian lận đang chạy, nó ngừng theo dõi chuột.
- **Kiểm tra máy**: tìm những thiết lập hay khiến máy chậm hoặc kém an toàn (màn hình cắm nhầm card, tần số quét thấp, RAM chưa chạy đủ tốc độ, tắt cập nhật, tắt chống virus, ổ đầy, phần mềm điều khiển từ xa...) và chỉ chỗ sửa. Chỉ xem, không tự thay đổi và không gửi gì đi.
- **Không tự cập nhật qua mạng.** Đường kết nối của phần cập nhật bị chặn ngay trong code, mục cài đặt tương ứng đã được bỏ.
- **Tên, logo, thư mục và dịch vụ riêng**, để không ghi đè lên Argus gốc nếu máy có cả hai. Tệp chạy bên trong vẫn tên là `argus.exe`.
- **Bỏ lời mời của dự án gốc**: thẻ xin tặng sao, liên kết nhóm trò chuyện, mục gửi báo cáo phần cứng.

Các công tắc của bản này nằm trong [`crates/argus-app/src/edition.rs`](crates/argus-app/src/edition.rs).

## Khi nào ứng dụng kết nối mạng

- Khi bạn bật **Cảm biến kernel** và máy chưa có driver PawnIO phù hợp: tải bộ cài chính thức từ GitHub của PawnIO, kiểm tra SHA-256 và chữ ký Windows trước khi cài.
- Khi bạn nhấp vào một liên kết: trình duyệt mở trang đó.

## Tạo bộ cài

**Trên GitHub:** mở thẻ **Actions → Tạo bộ cài → Run workflow**. Khi chạy xong, tải **VieTask-x64** ở cuối trang kết quả.

**Trên máy Windows:** cài Rust (MSVC), Node.js 26, Visual Studio Build Tools (Desktop development with C++) và NSIS 3.13, rồi chạy:

```powershell
node scripts/build.mjs --installer --arch x64
```

Bộ cài chưa có chữ ký số nên Windows SmartScreen có thể cảnh báo. Hãy so mã trong `SHA256SUMS.txt` trước khi gửi cho người khác.

## Giấy phép

[AGPL-3.0-or-later](LICENSE), giống Argus. Khi gửi bộ cài cho người khác, hãy gửi kèm liên kết tới đúng mã nguồn đã tạo ra nó. Thành phần của bên thứ ba: [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
