# G4 · Phiếu xác nhận đầu vào

**Quyết định ngày 21-12-2026.** Tiếp tục với Customers trong lab. Giữ mở Q-01, Q-03 và Q-04 cho staging. Dữ liệu bên dưới dành cho ứng dụng đích. Các giá trị lab chỉ phục vụ tái hiện [kết quả G4](results.md).

| Quyết định | Đầu vào thay thế đã dùng trong lab |
|---|---|
| Q-01 | [Bốn biến thể đọc Customers](workload.md), SqlClient 6.1.8 với SQL Authentication, TLS, không MARS và không pooling |
| Q-03 | [Ánh xạ customers-v1](../contracts.md), PostgreSQL 17.12 dùng một lần với bảng gốc có khóa chính và role chỉ đọc |
| Q-04 | CAP-04 dùng 2 phiên mỗi gateway trong 2 tiến trình. LOAD-01 dùng 1, 5, 10 phiên và ngưỡng chênh lệch p95 truy vấn nhỏ 10 ms của G3 |

**Hồ sơ staging.** D điền một bản cho mỗi ứng dụng, gắn mã tham chiếu vào [bảng điều phối](../status.md). Giữ tài liệu nhạy cảm trong nơi lưu trữ đã được tổ chức cấp quyền. Chỉ đưa thông tin đã ẩn danh và mã tham chiếu vào Git.

## Q-01 · Tác vụ và kết quả chuẩn

| Trường cần chốt | Giá trị hiện tại | Người xác nhận |
|---|---|---|
| Mã ứng dụng, chủ ứng dụng và tác vụ đọc đầu tiên | Chưa chọn | Chủ ứng dụng |
| Driver, phiên bản, runtime, kiểu đăng nhập, database logic, TLS, pooling, MARS, timeout và retry | Chưa nhận | A và D |
| Luồng từ lúc mở phiên đến lúc đóng, kể cả lệnh khởi tạo, RPC, SET và reset | Chưa nhận | A và B |
| Đầu vào đã thay dữ liệu thật, dữ liệu mẫu tương ứng, nguồn kết quả chuẩn và ngày chụp | Chưa nhận | D và chủ ứng dụng |
| Tần suất, độ đồng thời, kích thước dữ liệu và tỉ lệ từng loại truy vấn | Chưa đo | D và vận hành |
| Danh sách bắt buộc, ngoại lệ chấp nhận được, tác vụ bị chặn và người duyệt | Chưa xác nhận | Chủ ứng dụng |

D sao chép bảng dưới cho từng bước trong tác vụ. Thứ tự bước phải phản ánh đúng một phiên làm việc. Mẫu LAB-01 lấy từ G3. Bộ APP-04 trong lab chưa thay thế APP-01 của ứng dụng.

| Mã bước | Kiểu yêu cầu và đầu vào | Kết quả chuẩn | Phân loại của B | Bằng chứng |
|---|---|---|---|---|
| LAB-01 | RPC-01, `@minId int = 1`, TOP 2, tăng dần theo Id | Id int không NULL, Name nvarchar(50) cho phép NULL. Hàng 2 Huế, hàng 3 Đà Nẵng | Đã hỗ trợ trong lab | [Ca G3](../acceptance.md) |
| APP-01 | Chưa nhận truy vấn, kiểu, thứ tự và giá trị tham số đã ẩn danh | Chưa có tên, thứ tự, kiểu, giá trị, lỗi và trạng thái phiên mong đợi | Chờ Q-01 | Chưa có |

**Điều kiện đóng.** Chủ ứng dụng duyệt toàn bộ các bước bắt buộc, nguồn đối chiếu và tập dữ liệu tương ứng. Có thể dùng kết quả chuẩn từ đường ứng dụng hiện tại đã ẩn danh. So sánh SQL do PoSQL sinh với chính SQL đó chạy trực tiếp chỉ giúp đối chiếu hiệu năng, chưa chứng minh ngữ nghĩa T-SQL.

## Q-03 · Schema, quyền và độ mới dữ liệu

| Thông tin cần nhận | Bên xử lý | Bằng chứng cần lưu |
|---|---|---|
| Tên logic và tên vật lý của từng trường đọc, lọc hoặc sắp xếp | B và C | Bảng ánh xạ có phiên bản, kiểu, kích thước, NULL, khóa phân định và quy tắc tên |
| Collation, hoa thường, dấu, thứ tự NULL, làm tròn, thời gian và múi giờ nếu có | B và chủ ứng dụng | Ví dụ biên và kết quả được duyệt. Từ chối phép toán chưa giữ được ngữ nghĩa |
| Database, role, schema, RLS nếu có, quyền CONNECT, USAGE và SELECT tối thiểu | C và quản trị viên PG | Xác minh bằng role thật của staging, từ chối truy cập ngoài danh sách và quyền ghi |
| Nguồn dữ liệu, thời điểm chụp, độ trễ cập nhật cho phép, bản ghi đối chiếu | C và chủ ứng dụng | Hai đường cùng đọc dữ liệu tương đương. Xác định ai chịu trách nhiệm khi số liệu cũ |
| Cách phát hành mapping, phát hiện lệch schema và phục hồi phiên bản | B, C và D | Cặp image và mapping hợp lệ, kết quả MAP-04 và bản cấu hình trước đó |

**Điều kiện đóng.** B và C duyệt mapping ban đầu cùng quyền và bộ ca biên trước khi mở rộng compiler. Xác minh các kết quả thực thi trong MAP-04 trước khi nghiệm thu. Nếu dữ liệu hai nguồn cần đồng bộ, tách công việc này khỏi gateway và giữ tác vụ ở trạng thái bị chặn cho tới khi xác minh được độ mới.

## Q-04 · Ngân sách và người vận hành

| Thông số | Cách chốt | Giá trị ứng dụng |
|---|---|---|
| Số phiên thông thường và cao điểm | Theo quan sát ứng dụng, thêm ca cao hơn trần một phiên để kiểm tra từ chối | Chờ vận hành |
| Ngân sách PG | Điền M, R, O, H, N và L theo công thức bên dưới | Chờ quản trị viên PG |
| p50, p95, p99, tốc độ xử lý và lỗi ngoài dự kiến | Đặt giới hạn p95 tuyệt đối và chênh lệch p95 so với đường ứng dụng hiện tại cho từng tác vụ. Ghi cửa sổ đo và số mẫu tối thiểu | Chờ chủ ứng dụng |
| Thời gian hủy, dọn phiên, chờ lệnh, dừng nhận phiên và phục hồi | Đơn vị giây. Đo từ tín hiệu đến khi xác nhận bằng cả client và PG | Chờ A, C và vận hành |
| CPU, RSS và độ tăng bộ nhớ cho phép | Ghi giới hạn container, thời gian giữ tải và ngưỡng cảnh báo | Chờ vận hành |
| Tiêu chí dừng, cách chuyển về đường cũ, thời gian khôi phục tối đa và người được phép dừng | Ghi đầu mối chính, dự phòng và kênh trực theo mã vai trò | Chờ vận hành và chủ ứng dụng |

**Trần phiên đề xuất cho một instance** là `min(L, floor((M − R − O − H) / N))`. M là `max_connections`, R là số chỗ dự phòng cho quản trị, O là số kết nối đỉnh của hệ thống khác, H là dự phòng cho kiểm tra sức khỏe và hủy, N là số instance đồng thời lớn nhất tính cả lúc thay phiên bản, L là trần cấu hình đã kiểm chứng. Nếu N nhỏ hơn 1 hoặc kết quả dưới 1, dừng triển khai và tính lại. Kiểm tra thêm giới hạn role và database. Không nâng trần chỉ vì PG còn chỗ.

**Điều kiện đóng.** C, D, vận hành và chủ ứng dụng thống nhất các giá trị, người chịu trách nhiệm và cách đo trước lần chạy nghiệm thu. G3 cho phép 16 phiên và chỉ đo đến 10 phiên, với ngưỡng tham khảo tăng p95 tối đa 10 ms cho truy vấn nhỏ. Không tự gán các số này cho ứng dụng đích.

## Biên bản xác nhận

| Quyết định | Trạng thái | Mã người xác nhận và ngày | Phiên bản hoặc liên kết bằng chứng đã lọc |
|---|---|---|---|
| Q-01 | Mở | Chưa có | Chưa có |
| Q-03 | Mở | Chưa có | Chưa có |
| Q-04 | Mở | Chưa có | Chưa có |

Quay lại [kế hoạch G4](../g4.md) hoặc xem [ma trận nghiệm thu](acceptance.md).
