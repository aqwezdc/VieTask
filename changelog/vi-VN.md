# Nhật ký thay đổi

[简体中文](zh-CN.md) · [繁體中文](zh-TW.md) · [English](en-US.md) · [Español](es-ES.md) · [Deutsch](de-DE.md) · [日本語](ja-JP.md) · [한국어](ko-KR.md) · [Français](fr-FR.md) · [Русский](ru-RU.md) · [Türkçe](tr-TR.md) · [Português (Brasil)](pt-BR.md) · [Italiano](it-IT.md) · [עברית](he-IL.md) · [Українська](uk-UA.md) · [العربية](ar-SA.md) · **Tiếng Việt**

Những thay đổi của VieTask so với Argus gốc. Phiên bản lấy theo Argus mà VieTask dựa vào.

## [0.11.1](https://github.com/aqwezdc/VieTask/releases/tag/v0.11.1) - 2027-01-01

VieTask hỏi bạn trước khi tải bản mới.

### Tính năng mới

- **Danh sách chế độ chơi game**: Mỗi ứng dụng một dòng, có biểu tượng, số tiến trình, trạng thái hiện tại và nút Thêm hoặc Bỏ. Có thể chọn từ mọi ứng dụng đang chạy.
- **Hỏi trước khi tải**: Khi có bản mới, VieTask cho xem có gì thay đổi rồi để bạn chọn tải xuống, để sau hoặc bỏ qua bản đó. Tải xong, VieTask hỏi lại lần nữa trước khi cài.

### Sửa lỗi

- **Chế độ chơi game**: Rê chuột vào nút tay cầm ở trang Tiến trình sẽ thấy tính năng tự bật khi vào game đang bật hay tắt.
- **Nội dung mới của bản thử nghiệm**: Sau khi cập nhật lên một bản thử nghiệm, phần “Có gì mới” hiện đúng nội dung của bản đó, không còn hiện của bản trước.

## [0.11.0](https://github.com/aqwezdc/VieTask/releases/tag/v0.11.0) - 2027-01-01

Bản đầu tiên có cập nhật ngay trong ứng dụng: từ nay không cần tải bộ cài về cài tay.

### Tính năng mới

- **Cập nhật trong ứng dụng**: VieTask kiểm tra bản mới mỗi ngày một lần và chỉ cài khi bạn bấm. Bản cập nhật chỉ lấy từ trang phát hành của VieTask trên GitHub và phải có đúng chữ ký của VieTask. Có thể tắt tự động kiểm tra trong “Cài đặt → Cập nhật”.
- **Kênh ổn định và thử nghiệm**: Kênh ổn định dành cho mọi người. Chọn kênh thử nghiệm nếu muốn nhận bản mới sớm hơn.

## [0.10.1](https://github.com/Ray-lea/Argus/compare/v0.10.0...v0.10.1) - 2026-12-29

Bản VieTask đầu tiên, dựa trên mã nguồn Argus 0.10.1.

### Tính năng mới

- **Tiếng Việt**: Toàn bộ giao diện, hộp thoại và trình cài đặt có tiếng Việt, kể cả các cảnh báo quan trọng. Tiếng Việt là ngôn ngữ mặc định; có thể chuyển sang tiếng Anh trong “Cài đặt → Ngôn ngữ và giao diện”.
- **Giải thích tiến trình**: Chọn một chương trình thường gặp để xem nó là gì và có nên kết thúc hay không, ngay trong phần chi tiết.
- **Nhắc chương trình đáng ngờ**: Đánh dấu chương trình giả tên Windows, giả tài liệu hoặc bị thay đổi sau khi ký, kèm lý do. VieTask chỉ nhắc, không tự kết thúc gì. Có thể tắt trong phần “Dấu hiệu bên cạnh tên” của Cài đặt.
- **Chế độ chơi game**: Một nút ở trang Tiến trình giảm ưu tiên CPU của các ứng dụng nền bạn chọn. Khi tắt hoặc thoát, chúng trở lại như cũ. Chọn ứng dụng trong “Cài đặt → Quy tắc” hoặc từ menu chuột phải. Bật “Tự bật khi vào game” để nó tự lo; ứng dụng đang phát nhạc, gọi thoại hoặc dùng mic không bị giảm ưu tiên.
- **Làm mượt Windows**: Thêm mục “Làm mượt Windows” trong Cài đặt, gồm cuộn chuột mượt, thanh tác vụ trong suốt, kính mờ hoặc đổi màu, tự mờ khi có cửa sổ phóng to, icon ra giữa và gợn sóng khi bấm chuột. Tất cả mặc định tắt; khi thoát VieTask, mọi thứ trở lại như cũ. Cuộn mượt và gợn sóng tự tắt khi vào game.
- **Kiểm tra máy**: Mục mới trong Cài đặt, tìm những thiết lập hay khiến máy chậm hoặc kém an toàn rồi chỉ chỗ sửa. Chỉ xem, không tự thay đổi.
- **Danh sách tiến trình**: Mặc định xếp theo tên nên các dòng không còn nhảy liên tục. Bấm vào tiêu đề cột CPU hoặc Bộ nhớ để xếp theo mức dùng.
- **Cài song song**: VieTask dùng tên, thư mục và dịch vụ riêng nên không ghi đè lên Argus gốc.

### Khác

- **Không cập nhật từ Argus gốc**: VieTask không tải bản của Argus. VieTask chỉ kết nối mạng khi bạn bật cảm biến kernel và máy cần tải driver PawnIO, hoặc khi bạn nhấp vào một liên kết.
- **Bỏ lời mời của dự án gốc**: Không còn thẻ xin tặng sao, liên kết tới các nhóm trò chuyện và mục gửi báo cáo phần cứng cho Argus.
