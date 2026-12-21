# Bảng điều phối PoSQL

**G3 đã lên GitHub. G4 đang ở bước lập kế hoạch, chưa triển khai.**

[Commit G3 e462e7e](https://github.com/OrgGem/posql/commit/e462e7e4340c3d2e7aafcd88ec6d55a6b15742fa) là mốc hồi quy. [Kế hoạch G4](g4.md) gồm 12 đầu việc trong 6 tuần dự kiến. Chưa duyệt thí điểm với ứng dụng thật.

Ngày 21-12-2026 · Rust 1.95.0 · hợp đồng v0.3 · mapping `customers-v1` · Microsoft.Data.SqlClient 6.1.8 · PostgreSQL 17.12. Bản mã kiểm thử có mã nhận diện `f58259e32dd7` theo [hướng dẫn kiểm tra](acceptance.md).

## Tiến độ

| Mốc | Kết quả | Bằng chứng và giới hạn |
|---|---|---|
| G0 · Phạm vi và hợp đồng | Đủ cho lab | 5 crate, hồ sơ client và [mẫu RPC](contracts.md). Chỉ dùng Customers |
| G1 · TDS tới PG | 6/6 đạt lại | TLS, từ chối sai thông tin, đọc lại Huế → Hà Nội và báo lỗi khi dừng PostgreSQL |
| G2 · RPC và kiểu | 7/7 đạt lại | Bind int kể cả NULL, TOP và thứ tự NULL. COUNT và ISNULL được từ chối đúng |
| G3 · Hủy, truyền hàng, tải | 4/4 đạt trong lab | SES-01, SES-02, ERR-02 và LOAD-01. Diễn tập quay lui cục bộ thành công |
| G4 · Staging | Chưa chạy 11 ca | [Phiếu xác nhận](g4/inputs.md) và [nghiệm thu G4](g4/acceptance.md). D nhận Q-01 trước khi đánh giá ứng dụng |

Đã chạy 31 unit test Rust và [17 ca nghiệm thu](acceptance.md). Kết quả gồm cả kiểm thử từ chối. Dữ liệu mẫu đủ để xác nhận từng hành vi trong ma trận. Mức tương thích với ứng dụng thật còn phụ thuộc vào các truy vấn bắt buộc và giao thức driver của ứng dụng.

**Quyết định G3.** Giữ cấu hình chỉ đọc, tối đa 16 phiên và chỉ nghe trên loopback. Đã đo đến 10 phiên. Chặng PG chưa có TLS. Chưa chạy SQL Server theo yêu cầu hoãn tải. Chưa có căn cứ cam kết SLA, thay thế SQL Server hoặc cấp lưu lượng thật.

## Khởi động G4

| Đầu mối | Có thể bắt đầu ngay | Phụ thuộc trước khi nghiệm thu |
|---|---|---|
| [A4](streams/a-tds.md) | Tạo ca hủy khi đường ghi TLS bị chặn và kiểm tra dừng nhận phiên | Hồ sơ Q-01, đường hủy có TLS từ C, thời hạn Q-04 |
| [B4](streams/b-compiler.md) | Chuẩn bị bảng phân loại mẫu và ca hồi quy từ Customers | Bộ tác vụ Q-01, mapping Q-03 và dữ liệu chuẩn độc lập |
| [C4](streams/c-postgres.md) | Kiểm tra CA và hostname trên cả đường đọc lẫn đường hủy ở lab | Quyền staging, schema Q-03, giới hạn Q-04 |
| [D4](streams/d-integration.md) | Lập CI, thiết kế image chạy không đặc quyền và nhận tác vụ | Chủ ứng dụng xác nhận Q-01, vận hành chốt Q-04 và lịch diễn tập |

## Bàn giao G3

| Luồng và tệp bàn giao | Đã giao | Việc nhận tiếp theo và đầu mối |
|---|---|---|
| [A3 · TDS và phiên](streams/a-tds.md) | ROW theo từng gói, DONE_ATTN, lỗi giữa luồng và đóng đúng phiên | A nhận cấu hình client từ D. Xác nhận reset và hủy khi thao tác ghi TLS bị chặn trước khi mở rộng |
| [B3 · Biên dịch](streams/b-compiler.md) | Plan gắn phiên bản, giới hạn cột dùng chung và 35 truy vấn phủ định | B nhận mẫu SQL từ D. Phân loại theo tác vụ, duyệt kiểu và mapping với C |
| [C3 · PostgreSQL](streams/c-postgres.md) | Kênh 8 hàng, token hủy, kiểm tra schema có khóa, đối chứng trực tiếp | C đối chiếu schema thật với B, kiểm tra TLS hai đường đọc và hủy, đo chi phí catalog với D |
| [D3 · Tích hợp](streams/d-integration.md) | Hồi quy, JSON tải, diễn tập hai cấu hình và [cách chạy lại](../README.md) | D làm việc với chủ ứng dụng và vận hành để có dữ liệu thật đã ẩn thông tin, ngưỡng tải và người quyết định quay lui |

## Quyết định còn phụ thuộc bên ngoài lab

| ID | Phụ trách và đầu vào | Điều kiện đóng | Phạm vi khi chưa đóng |
|---|---|---|---|
| Q-01 · Mở | D và chủ ứng dụng | Xác nhận driver, kiểu đăng nhập, cấu hình, mẫu tác vụ bắt buộc và kết quả mong đợi đã ẩn dữ liệu | Customers và SqlClient đã ghim |
| Q-02 · Đã đóng 21-12-2026 | A và D | Codec TDS Rust, mssql-mock-tds chỉ tham khảo, CA và PKCS#12 dùng một lần | [ADR 0001](decisions/0001-gateway.md) |
| Q-03 · Mở | B và C | Chốt schema, collation, kiểu, quyền và phiên bản mapping cho từng tác vụ đích | Từ chối ngoài ánh xạ cố định |
| Q-04 · Mở | C, D và vận hành | Chốt ngân sách PG, ngưỡng thực tế, thời gian đo dài, người vận hành và người có quyền dừng | Áp dụng ngưỡng kỹ thuật trong lab. Chưa cho thí điểm bên ngoài |

## Điều kiện ra khỏi lab

D chỉ đề nghị thí điểm sau khi Q-01, Q-03 và Q-04 đóng, toàn bộ tác vụ bắt buộc qua kiểm tra dữ liệu và metadata, TLS đến PG được xác minh, tải đạt mục tiêu đã duyệt và quay lui được diễn tập trong staging. Thử nghiệm hiện tại chỉ đổi cấu hình giữa hai tiến trình cùng binary trên dữ liệu tạm. Xem [kế hoạch](plan.md) để đối chiếu tiêu chí từng luồng.

Mỗi luồng ghi thay đổi và kết quả vào mục bàn giao của mình. D cập nhật bảng này và lưu log sau mỗi lần ghép theo [quy ước phối hợp](coordination.md). Khi đóng một Q, ghi ngày và quyết định để người nhận có thể tra cứu.
