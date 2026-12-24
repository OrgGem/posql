# ADR 0003 · Tách lệnh phiên và truy vấn hai bảng

**24-12-2026 · Đã áp dụng CHG-005 cho [G7](../g7.md) trong lab tại `519a6cc`.** Giữ hồ sơ Customers mặc định. Mở hồ sơ `sales-v2` có giới hạn trong lab, chạy trên cùng kiến trúc Rust, không yêu cầu cài extension trên PostgreSQL.

## Vấn đề

Compiler G6 trả về một QueryPlan cho mọi câu được nhận. Cờ `reads_customers` chỉ phân biệt câu có và không đọc Customers. Nếu thêm một bảng mà chỉ giữ cờ này, executor không biết cần kiểm tra quyền và OID nào. Máy chủ cũng chưa có nhánh xử lý lệnh phiên độc lập với executor. Tên khách có thể lặp qua nhiều đơn, nên mốc Id của Customers không đủ để phân trang sau JOIN.

## Phương án

| Phương án | Thuận lợi | Chi phí hoặc rủi ro |
|---|---|---|
| Mở rộng mọi truy vấn ngay trong hồ sơ G6 | Một cấu hình cho client | Thay đổi hành vi từ chối đã cam kết, dễ buộc hệ đang chạy phải có Orders |
| Hai hồ sơ, cùng compiler với danh sách phép toán cho phép | Giữ cách chạy cũ, biết chính xác nguồn nào phải kiểm tra, đo và quay lui độc lập | Mỗi mẫu mới cần metadata, ví dụ đúng, lỗi và kiểm thử hai hồ sơ |
| Catalog động và hỗ trợ JOIN tổng quát | Đọc được nhiều schema | Cần thêm quy tắc tên, ép kiểu, quyền, chi phí truy vấn, collation và giới hạn kế hoạch |
| Dùng view tổng hợp phía PG | Ít công việc ở compiler | Phụ thuộc thay đổi đối tượng tại PG và phải đánh giá quyền chủ sở hữu view, không kiểm tra được đường JOIN như mục tiêu G7 |

## Lựa chọn đề nghị

1. Dùng hai hồ sơ cố định khi khởi động. A giải mã TDS như trước. B phân loại toàn bộ yêu cầu hợp lệ thành lệnh phiên hoặc kế hoạch dữ liệu. Chỉ A sở hữu cờ NOCOUNT. Trả danh tính PoSQL rõ ràng. Không giả lập phiên bản sản phẩm Microsoft, không chuyển lệnh chưa hỗ trợ tới PG.
2. Thay cờ một bảng bằng tập nguồn hữu hạn. C khóa hai bảng theo một thứ tự, kiểm quyền, schema và OID ngay trong giao dịch đọc. Kế hoạch cũ chỉ đọc Customers vẫn giữ ánh xạ cũ. Kế hoạch hai bảng phải dùng đúng ánh xạ `sales-v2`.
3. Giới hạn J theo khóa duy nhất của đơn và K theo cùng điều kiện nối. ISNULL chỉ dùng với cột số nguyên và hằng 0, tránh quy tắc cắt chuỗi. COUNT ép int4 có kiểm tra tràn. Cột boolean nullable phải biểu diễn được ba trạng thái. Không dùng NULL thay false.
4. Giữ mỗi trang là một giao dịch riêng theo [ADR 0002](0002-pagination.md). Không lưu kết quả hay danh sách đơn trên gateway. Chỉ bảo đảm không mất hoặc lặp khóa khi dữ liệu ổn định. Phép đếm và các trang có thể khác nhau nếu có ghi đồng thời.

## Kiểm tra tính khả thi trước khi triển khai

Ngày 24-12-2026 UTC, thử độc lập trên bộ công cụ của `595b5f3` với [các mẫu](../g7/workload.md). Đây là kết quả kiểm tra thiết kế. Phép thử này có trước khi ghép gateway. Xem [kết quả trên ứng viên](../g7/results.md) để đánh giá tích hợp.

- Rust với `sqlparser` 0.64.0, MsSqlDialect và giới hạn đệ quy 16 phân tích được 11 câu đơn gồm J1, J2, J1 hằng, K1, K2, hai SET và bốn dạng SELECT nhận diện. J2 có nút Inner, CompoundIdentifier và Function. SET NOCOUNT tạo SetSessionParam. Việc parse được không quyết định một câu có hợp lệ với gateway hay không.
- PostgreSQL 17.12 tạm, `SET ROLE posql_reader`, giao dịch READ ONLY và khóa ACCESS SHARE trên ONLY từng bảng. PREPARE và EXECUTE câu tham chiếu trả bốn trang F, đúng mốc NULL, TOP 0 và số đếm 5, 3, 0, 0. Sau thay đổi F, hai khóa kế tiếp là 21, 25 với tên vừa cập nhật. Bộ L khớp 2.501 hàng ở cả hai cỡ, 11 và 4 yêu cầu đọc trang. Kiểm tra riêng ép 2.147.483.647 thành int4 thành công và 2.147.483.648 báo lỗi vượt phạm vi.
- Để tái hiện, tạo F hoặc L trong PG tạm theo bảng mẫu. Chạy câu tham chiếu J2 bằng PREPARE với hai int4, bỏ WHERE cho J1. Gọi lần lượt theo khóa cuối. Với K2 dùng một int4, K1 bỏ WHERE. Đối chiếu danh sách độc lập, không cần chạy gateway. D7.2 sẽ tự động hóa phép so sánh qua driver.

## Hệ quả và điều kiện xem lại

D đã cập nhật đồng bộ năm crate khi thêm kiểu bit và nguồn mới. C chỉ giữ một SELECT bảng trong phiên, vì vậy lượt K1 → J1 → J2 có thể thay statement nhiều lần. Đo chi phí bằng chẩn đoán riêng trước khi cân nhắc thêm cache. Nếu ứng dụng cần SET khác, giao dịch xuyên trang, COUNT_BIG hay schema không cố định, mở thay đổi hợp đồng riêng với mẫu đã ẩn dữ liệu. Khi quay lui, ngừng phát các lệnh G7 và dùng lại client G6 theo [BACK-07](../g7/acceptance.md).
