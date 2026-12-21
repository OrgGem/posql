# G4 · Nghiệm thu staging và quay lui

**Chưa nghiệm thu trên staging.** [Báo cáo Customers](results.md) ghi phần đã kiểm chứng trên hạ tầng tạm cho từng mã ca. D chỉ ghi đạt khi có bằng chứng cho đúng phiên bản mã, image, mapping, driver, dữ liệu và môi trường. Dùng [phiếu đầu vào](inputs.md) để tra phạm vi và ngưỡng. Ca chưa có dữ liệu hoặc chưa chạy vẫn chặn quyết định thí điểm.

## 11 ca bắt buộc

| Mã | Dẫn dắt | Thử nghiệm và kết quả để đạt | Bằng chứng |
|---|---|---|---|
| CI-04 | D | Từ checkout sạch, kiểm tra định dạng, Clippy, test Rust và build client từ lockfile. Chạy lại 16 ca qua driver trên PG tạm và LOAD-01 trong job riêng. Image chạy không đặc quyền, quét theo chính sách phát hành, thiếu cấu hình bảo mật thì không nhận phiên staging | Log CI, mã SHA, digest image, báo cáo [17 ca G3](../acceptance.md) và kiểm tra khởi động |
| TDS-04 | A + D | Dùng đúng driver, xác thực và lệnh khởi tạo của Q-01. Chứng chỉ sai CA, sai tên, tài khoản sai hoặc database ngoài quyền đều bị từ chối. Kiểm tra thay chứng chỉ và đăng nhập lại. Không lộ thông tin đăng nhập | Kết quả từng ca, số phiên PG trước và sau |
| PG-TLS-04 | C + A | Xác minh tên và CA cho cả kết nối đọc lẫn kết nối hủy. Thử CA không tin cậy, tên sai và PG không cung cấp TLS. Không được chuyển sang kết nối rõ. Khi gửi hủy thất bại phải đóng phiên, cảnh báo và xác minh lệnh PG kết thúc trong hạn | Ma trận đúng/sai của hai đường, trạng thái TLS và phiên PG |
| SQL-04 | B + D | Mỗi mẫu Q-01 có plan đúng kiểu hoặc lỗi dự kiến. Bind lặp, NULL, alias, thứ tự, giới hạn độ dài và ca biên theo kiểu thật. Lệnh ghi, nhiều statement và tính năng chưa duyệt phải bị chặn trước executor | So sánh plan với mẫu đã duyệt và số lần gọi executor của ca bị từ chối bằng 0 |
| MAP-04 | B + C | So sánh schema, khóa và quyền với Q-03. Đổi kiểu ở cột lọc/sắp xếp trên bản sao riêng hoặc gửi plan sai phiên bản. Không trả metadata sai. Khôi phục mapping và mở phiên mới đọc đúng | Phiên bản schema, lỗi, kiểm tra quyền và kết quả sau khôi phục |
| CAN-04 | A + C | Giữ khóa, ngừng đọc tới khi thao tác ghi TLS thực sự bị chặn, thử hủy và ngắt kết nối trong các ca riêng. Giữ phiên thứ hai đọc bình thường. Kết thúc đúng hạn, ACK nếu còn đồng bộ, đóng phiên lỗi, không báo thành công sau lỗi | Dòng thời gian client và PG, dấu hiệu ghi bị chặn, số lệnh còn lại bằng 0. Phân biệt hủy chủ động với timeout |
| CAP-04 | C + A | Mở đến trần đã chốt, thêm một phiên, đóng một phiên rồi mở lại. Thử lặp khi có hai bản chạy song song. Không vượt ngân sách PG, không ảnh hưởng các phiên đang chạy, chỗ trống dùng lại được | Dãy số kết nối theo role và instance, mức trước và sau thử |
| APP-04 | D + B | Chạy toàn bộ tác vụ từ đăng nhập tới đóng kết nối qua driver thật. Khớp 100% bước bắt buộc của Q-01 về giá trị, metadata, thứ tự, lỗi, trạng thái và độ mới dữ liệu. Không chấp nhận bước bắt buộc bị từ chối | Kết quả từng bước so với nguồn chuẩn độc lập và xác nhận của chủ ứng dụng |
| LOAD-04 | D + C | Đo tải thông thường, cao điểm và kéo dài trên staging theo Q-04. Đạt ngưỡng cho từng tác vụ và không sai dữ liệu, không rò phiên. Phân biệt lỗi cố ý tạo với lỗi ngoài dự kiến | JSON từng lượt, thời gian mở phiên, phân vị, thông lượng, bộ nhớ, CPU, số kết nối và số lỗi |
| OPS-04 | D + A | Kiểm tra sẵn sàng, cảnh báo, phục hồi khi PG mất kết nối, xoay chứng chỉ và dừng nhận phiên khi rút instance. Dừng có thời hạn, quyền và log đúng chính sách. | Nhật ký diễn tập, chỉ số trước và sau, tên vai trò trực và thời gian khôi phục |
| BACK-04 | D + vận hành | Diễn tập quay lui theo bốn bước bên dưới. Tác vụ chuẩn phải đọc được qua đường cũ trong hạn Q-04, không còn phiên thừa | Mốc thời gian, kết quả đọc đối chiếu và số phiên PG trước và sau |

## BACK-04 · Diễn tập quay lui

1. **Chuẩn bị.** Vận hành giữ đường truy cập đang hoạt động cùng cấu hình và chứng chỉ còn hiệu lực. D chạy tác vụ chuẩn để ghi mốc ban đầu. Lưu digest của bản ứng viên, phiên bản mapping và cách chọn đúng một client staging.
2. **Chuyển thử.** Chỉ chuyển client đã chọn, mở phiên mới, xác nhận đúng endpoint và kết quả. Tạo tình huống từ chối quyền đọc trên role thử riêng hoặc làm bản ứng viên mất trạng thái sẵn sàng trong môi trường cô lập.
3. **Dừng và hoàn tác.** Bắt đầu bấm giờ khi phát hiện lỗi. Vận hành dừng cấp phiên mới vào bản thử, chuyển cấu hình client về đường cũ, đóng hoặc hủy phiên thử theo hạn và mở lại kết nối. Không phát lại kết quả dở dang. Không phục hồi bằng cách đưa bản G3 chỉ chạy loopback vào production.
4. **Xác minh.** D đo đến khi tác vụ chuẩn thành công qua đường cũ. C kiểm tra số kết nối và lệnh PG của bản thử trở về mức ban đầu, A kiểm tra các phiên ngoài thử nghiệm, B đối chiếu kết quả. BACK-04 chỉ đạt khi thời gian trong hạn Q-04 và không còn sai lệch. Nếu thất bại, giữ đường cũ, lưu bằng chứng và chặn thử lại cho tới khi có bản sửa đã kiểm tra.

## Quy trình đo LOAD-04

- **Đối chứng lab.** `python3 tests/load.py --full` dùng PostgreSQL tạm với 1, 5 và 10 phiên, ba lượt, mỗi đường làm nóng 60 giây và đo 300 giây. Tối thiểu khoảng 108 phút cho hai đường. Thực hiện riêng với CI nhanh. Kết quả lab không thay thế số liệu staging.
- **Staging.** D chuẩn bị bộ chạy riêng dùng dữ liệu đã duyệt. Đo đường ứng dụng đang sử dụng, SqlClient qua PoSQL và PG trực tiếp trên cùng bộ dữ liệu, cùng thứ tự tác vụ và tầng mạng tương đương. Xác minh đúng kết quả trước mỗi lần đo. PG trực tiếp dùng để phân tích chi phí. Đường ứng dụng hiện hữu là mốc so sánh cho quyết định thí điểm.
- **Đề xuất để chốt ở Q-04.** Đảo thứ tự các đường giữa ba lượt, làm nóng 60 giây, đo ít nhất 5 phút mỗi mức và giữ tải thông thường 60 phút để kiểm tra tăng bộ nhớ. Điều chỉnh theo chu kỳ thật. Tách thời gian mở phiên, báo số mẫu mỗi phân vị, không cộng hoặc lấy trung bình p95 các lượt. Nếu thiếu mẫu, kéo dài lần chạy.
- **An toàn.** Không trỏ script G3 vào hệ thống đang phục vụ. Thử mất kết nối, khóa, thay quyền, đổi schema và tăng tải quá trần chỉ trong môi trường dùng riêng có quyền kiểm soát. Không đưa SQL thô hay dữ liệu nhạy cảm vào kết quả.

## Quyết định và giới hạn thí điểm

**Dừng ngay** nếu sai dữ liệu, sai kiểu, vượt quyền, kết nối không còn xác minh TLS, mất cô lập giữa các phiên hoặc còn lệnh PG sau hạn. Dừng theo ngưỡng và cửa sổ Q-04 khi độ trễ, lỗi hoặc tài nguyên vượt giới hạn. Người trực có quyền chuyển về đường cũ mà không chờ kết thúc phép đo.

**Chỉ đề xuất thí điểm** khi Q-01, Q-03, Q-04 đã đóng, 11/11 ca đạt, các ca G3 được duy trì và chủ ứng dụng cùng vận hành ký xác nhận. Ghi phạm vi một client, giờ bắt đầu/kết thúc, người trực, điều kiện dừng và lần rà soát tiếp theo. Việc cấp lưu lượng thật cần quyết định triển khai riêng.

D lưu báo cáo đã lọc theo `docs/evidence/g4/<revision>/` khi có kết quả. Mỗi dòng có mã ca, môi trường, phiên bản, người thực hiện, thời điểm, kỳ vọng, kết quả, trạng thái và mã bằng chứng. Chưa có dữ liệu thì ghi rõ lý do trong [bảng điều phối](../status.md). Xem [kế hoạch G4](../g4.md).
