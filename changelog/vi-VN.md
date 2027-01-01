# Nhật ký thay đổi

[简体中文](zh-CN.md) · [繁體中文](zh-TW.md) · [English](en-US.md) · [Español](es-ES.md) · [Deutsch](de-DE.md) · [日本語](ja-JP.md) · [한국어](ko-KR.md) · [Français](fr-FR.md) · [Русский](ru-RU.md) · [Türkçe](tr-TR.md) · [Português (Brasil)](pt-BR.md) · [Italiano](it-IT.md) · [עברית](he-IL.md) · [Українська](uk-UA.md) · [العربية](ar-SA.md) · **Tiếng Việt**

Những thay đổi của VieTask so với Argus gốc. Phiên bản lấy theo Argus mà VieTask dựa vào.

## [0.10.1](https://github.com/Ray-lea/Argus/compare/v0.10.0...v0.10.1) - 2026-12-29

Bản VieTask đầu tiên, dựa trên mã nguồn Argus 0.10.1.

### Tính năng mới

- **Tiếng Việt**: Toàn bộ giao diện, hộp thoại và trình cài đặt có tiếng Việt, kể cả các cảnh báo quan trọng. Tiếng Việt là ngôn ngữ mặc định; có thể chuyển sang tiếng Anh trong “Cài đặt → Ngôn ngữ và giao diện”.
- **Giải thích tiến trình**: Chọn một chương trình thường gặp để xem nó là gì và có nên kết thúc hay không, ngay trong phần chi tiết.
- **Nhắc chương trình đáng ngờ**: Đánh dấu chương trình giả tên Windows, giả tài liệu hoặc bị thay đổi sau khi ký, kèm lý do. VieTask chỉ nhắc, không tự kết thúc gì. Có thể tắt trong phần “Dấu hiệu bên cạnh tên” của Cài đặt.
- **Chế độ chơi game**: Một nút ở trang Tiến trình giảm ưu tiên CPU của các ứng dụng nền bạn chọn. Khi tắt hoặc thoát, chúng trở lại như cũ. Chọn ứng dụng trong “Cài đặt → Quy tắc” hoặc từ menu chuột phải.
- **Làm mượt Windows**: Thêm mục “Làm mượt Windows” trong Cài đặt, gồm cuộn chuột mượt, thanh tác vụ trong suốt hoặc kính mờ, và đưa icon ra giữa. Tất cả mặc định tắt; khi thoát VieTask, mọi thứ trở lại như cũ. Cuộn mượt tự tắt khi vào game.
- **Cài song song**: VieTask dùng tên, thư mục và dịch vụ riêng nên không ghi đè lên Argus gốc.

### Khác

- **Không tự kết nối để cập nhật**: Đã tắt phần tự kiểm tra và tải bản cập nhật. VieTask chỉ kết nối mạng khi bạn bật cảm biến kernel và máy cần tải driver PawnIO, hoặc khi bạn nhấp vào một liên kết.
- **Bỏ lời mời của dự án gốc**: Không còn thẻ xin tặng sao, liên kết tới các nhóm trò chuyện và mục gửi báo cáo phần cứng cho Argus.
