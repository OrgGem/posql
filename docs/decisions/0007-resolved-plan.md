# ADR 0007 · Kế hoạch truy vấn đã phân giải tên và kiểu

**Đề xuất ngày 25-12-2026 cho [G9](../g9.md).** Áp dụng trước cho truy vấn đọc của EF Core và Dapper. Toàn bộ compiler và catalog nằm trong Rust. Ứng dụng thử bên ngoài chỉ gửi lệnh TDS. Các kiểu dưới đây là thiết kế dự kiến. [Hợp đồng G8.1](../contracts.md) tiếp tục áp dụng cho hai hồ sơ cũ.

## Phần đã áp dụng trong G9.1

[`ResolvedPlan`](../../crates/posql-compiler/src/catalog.rs) hiện đại diện một truy vấn đọc một bảng. [Bộ phân giải](../../crates/posql-compiler/src/catalog/resolve.rs) gắn từng tham chiếu với cột của snapshot, kiểm kiểu và vị trí bind, sau đó phát SQL đã trích dẫn. `Source::Catalog` mang ID bảng và digest của snapshot. Tên cột TDS nằm trong `Column`, độc lập với bí danh nội bộ của PG. `Kind` giới hạn ở int, bit và nvarchar(50), giá trị bind hiện chỉ là int hoặc NULL của int. Hợp đồng `TypeSpec` tổng quát, JOIN và biểu thức lồng trong đề xuất còn ở các mốc sau. [G9.1](../g9/results.md) công bố đúng tập ca đã thử.

## Vì sao cần thêm một bước

Trước G9.1, trong [`requests`](../../crates/posql-server/src/main.rs), `tds::decode` chuyển SQLBatch hoặc RPC tới [`classify`](../../crates/posql-compiler/src/lib.rs). Lệnh phiên được xử lý tại gateway. Với dữ liệu, `sqlparser` tạo cây cú pháp (AST). Hàm `plan` cho Customers và [`sales::plan`](../../crates/posql-compiler/src/sales.rs) cho JOIN vừa kiểm mẫu vừa sinh SQL. [`QueryPlan`](../../crates/posql-core/src/lib.rs) đã chứa SQL PostgreSQL, nguồn hữu hạn, cột và bind int có thể NULL. [`Prepared::select`](../../crates/posql-postgres/src/prepared.rs) chuẩn bị mọi bind bằng INT4.

AST mô tả những gì client viết. Với `LEFT JOIN`, cột khóa chính bên phải có thể trả NULL. Với `UNION`, hai nhánh có thể cần chuyển kiểu trước khi loại trùng. In lại AST hoặc thay tên hàm trực tiếp không giải quyết được các quyết định này.

## Phương án và đánh đổi

Duy trì các nhánh nhận diện chính xác cho phép bảo toàn hai hồ sơ lịch sử, nhưng khó kết hợp nhiều bảng và luật kiểu. Chuyển đổi cú pháp trực tiếp bằng thư viện tổng quát vẫn phải bổ sung phân giải tên, quyền và metadata. Chọn kế hoạch có kiểu trong Rust, dùng lại `sqlparser` và tách các lớp để kiểm thử độc lập. Chi phí gồm duy trì luật kiểu, chuyển đổi hai hồ sơ cũ và đối chiếu mỗi lần mở rộng. Không triển khai optimizer vật lý riêng.

## Quyết định đề xuất

Giữ AST trong compiler. Chỉ sinh SQL sau khi phân giải **một câu đọc hoàn chỉnh** thành `ResolvedPlan`. Tái sử dụng phép toán, kiểu và vị trí bind. Giá trị thuộc từng yêu cầu. Với [chuỗi SET khởi tạo của Tedious](../g9/tds.md), xử lý riêng đúng mẫu đã duyệt, không mở batch tùy ý.

1. **Tra cứu.** Giữ một [`CatalogSnapshot`](../decisions/0006-catalog.md) suốt lần phân giải và thực thi. Tra tên theo database, role và phạm vi. Mỗi lần xuất hiện bảng có định danh riêng để phân biệt hai bí danh của cùng `TableId`. Cột vật lý tham chiếu `ColumnId`. Cột dẫn xuất tham chiếu vị trí đầu ra. Tên mơ hồ, không được phép hoặc không xác định đều bị từ chối.
2. **Lập kế hoạch đọc.** Biểu diễn nguồn, JOIN, lọc, nhóm, tổng hợp, HAVING, chiếu, loại trùng, phép tập hợp, sắp xếp và phân trang bằng các biến thể hữu hạn. CTE không đệ quy và truy vấn con có phạm vi riêng. Tham chiếu tương quan phải chỉ rõ phạm vi ngoài. Kiểm giới hạn độ sâu, số nút, nguồn và bind trước khi sinh SQL. Mỗi biến thể và tổ hợp cần ca hỗ trợ cụ thể.
3. **Phát lệnh PG.** B sinh tên vật lý đã trích dẫn từ catalog, bí danh nội bộ, toán tử đã duyệt và tham số có kiểu. Không ghép đoạn SQL client. C nhận SQL, danh sách đối tượng phụ thuộc, kiểu bind và mô tả kết quả. Trong giao dịch đọc, C khóa theo thứ tự ổn định, kiểm lại quyền, OID và cấu trúc hiện hành trước khi chạy, kể cả khi dùng lại statement.

Khóa tái sử dụng phải phân biệt hồ sơ, database, role, phiên bản catalog, tùy chọn phiên ảnh hưởng ngữ nghĩa, SQL, OID và kiểu tham số theo thứ tự. Loại statement khi phụ thuộc thay đổi. Không lưu kết luận về quyền hoặc giá trị bind. Chưa tăng số ô cache.

## Ví dụ phân giải

Mẫu dự kiến của G9 dùng hai tham số int khai báo theo thứ tự `@last`, `@take`.

```sql
SELECT TOP (@take) c.Id AS [Key]
FROM dbo.Customers AS c
WHERE c.Id > @last AND c.Id <> 7
ORDER BY c.Id
```

Với ánh xạ Customers, B có thể phát câu sau.

```sql
SELECT t0."customer_id" AS "v0"
FROM ONLY "public"."customers" AS t0
WHERE t0."customer_id" > $2::integer AND t0."customer_id" <> $3::integer
ORDER BY t0."customer_id" ASC LIMIT $1::integer
```

`BindSlot` đánh số theo lần xuất hiện đầu tiên trong T-SQL. `$1` nhận `@take`, `$2` nhận `@last`, `$3` nhận hằng dữ liệu 7. Tên lặp dùng lại vị trí cũ. Kiểm khai báo RPC, kiểu trên dây, giá trị và miền TOP mỗi lần. Khi `@last` nhận NULL, phép so sánh trả UNKNOWN. NULL ở `@take` bị từ chối trước PG. Không chuyển NULL thành 0 hoặc tự đổi dấu bằng thành IS NULL.

Phân biệt hằng dữ liệu với thành phần cú pháp như độ chính xác trong `decimal(18,2)`, hướng sắp xếp và giới hạn nội bộ do gateway đặt. Kiểm miền hoặc chọn từ tập đóng cho các thành phần này. Giữ cách phát TOP hằng và [hàng phát hiện tràn](../g8.1/limits.md) của hồ sơ cũ.

## Hợp đồng kiểu và lỗi

`TypeSpec` mang kiểu logic, độ dài, precision, scale và collation khi thích hợp. NULL vẫn có kiểu. `ColumnSpec` ghi thứ tự, nhãn client, kiểu và khả năng nhận NULL. Trong ví dụ, TDS trả `Key` kiểu int không NULL, kể cả khi rỗng. C kiểm cột PG theo vị trí, kiểu và typmod trước khi A phát COLMETADATA. A mã hóa theo kiểu logic.

| Điểm dễ lệch | Điều kiện mở hỗ trợ |
|---|---|
| Chuỗi | Đo NVARCHAR theo đơn vị UTF-16. Kiểm collation, dấu cách cuối, escape và mẫu ngoặc vuông. Không mặc định dịch LIKE sang ILIKE |
| Số và thời gian | Tính kiểu kết quả theo toán tử trước khi chạy. Kiểm làm tròn, tràn, độ chính xác thời gian và múi giờ. Không qua số thực cho decimal |
| Tổng hợp | Phân biệt COUNT(*) với COUNT(cột) bỏ NULL. COUNT trả int có kiểm tràn, COUNT_BIG cần bigint riêng. Kiểm metadata và tập rỗng có hoặc không GROUP BY |
| NULL và thứ tự | Kiểm logic ba trị, kiểu trả về của ISNULL, vị trí NULL từng khóa, khóa phân xử khi phân trang và số bản sao của UNION ALL |

`GatewayError` phân biệt bước lỗi, loại lỗi và trạng thái đã phát hàng. Câu ngoài phạm vi bị từ chối trước executor. Giữ mã 50001 và 50002 theo hợp đồng cũ. Lỗi muộn không xác nhận thành công, không phát lại, phải dọn giao dịch. Chỉ ánh xạ thêm mã TDS khi đã kiểm hành vi của driver. Không đưa SQL, bind hoặc lỗi PG thô vào phản hồi và log.

## Ghép và quay lui

- **G9.** Bật đường đọc mới theo hồ sơ riêng. So hai compiler trên phần giao nhau bằng mẫu tổng hợp. Kiểm SQL, bind, metadata, hàng, lỗi và ca từ chối. Chạy truy vấn EF Core và Dapper thực tế trong lab, đo chi phí biên dịch riêng. Mở lần lượt kiểu và SELECT một bảng, JOIN, tổng hợp, phép tập hợp, CTE và truy vấn con. Mẫu chưa đạt phải bị từ chối. Quay lui bằng hồ sơ cũ trên phiên mới.
- **G10 trở đi.** Tách DML và trạng thái giao dịch. `OUTPUT inserted/deleted` cần kiểm ảnh hàng trước và sau, trigger, lỗi và rollback trước khi cân nhắc RETURNING. DDL cho migration cần quyết định riêng. G11 ưu tiên thủ tục đăng ký, RPC và batch. G12 dùng cùng catalog cho công cụ ORM. G13 xét role, pool và TVP. G14 kiểm vận hành.
- **G15.** Bắt đầu bộ đối chiếu từ G9. Chỉ ghi tương thích SQL Server khi có kết quả tham chiếu thật trên cùng dữ liệu và tùy chọn phiên. Staging vẫn mở.
