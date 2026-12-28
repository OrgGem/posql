# G9.7 · Kết quả chức năng ORM và T-SQL

**Ứng viên Rust `226528c7160b77ceb41da6c3e57de531cf5cb4db`.** Trên bảy bảng PostgreSQL 17.12, cả ba client đọc đúng 54 nghiệp vụ, **162/162 tổ hợp, 660/660 lần đọc, 16/16 CTE riêng và 12/12 quy trình**. Trong 144 lần đọc bổ sung có 80 lần trước đây gateway từ chối. Không có ca bị chặn hay bỏ qua trong mẫu chức năng này. **[REG-97 còn mở](#hồi-quy)** vì 2/53 bước vượt ngưỡng độ trễ.

[Ma trận theo ID](../evidence/g9/226528c/g9.7/matrix97.json) · [So sánh v6 và v7, liên kết từng bước](../evidence/g9/226528c/g9.7/summary97.json) · [Manifest](../evidence/g9/226528c/g9.7/manifest.json) · [Kiểm lại](runbook.md) · [Bàn giao và SHA](../status.md#bàn-giao-g97)

## Ứng dụng đã làm được gì

| Ứng dụng | R43–R54 ở v6 | R43–R54 ở v7 | R01–R54 ở v7 | Hàng / tập rỗng | CTE riêng | Quy trình |
|---|---:|---:|---:|---:|---:|---:|
| EF Core SQL Server 10.0.6 | 18/48 | 48/48 | 220/220 | 451 / 52 | Ngoài phạm vi | 4/4 |
| Dapper 2.1.66 | 23/48 | 48/48 | 220/220 | 451 / 52 | 8/8 | 4/4 |
| Tedious 18.6.1 | 23/48 | 48/48 | 220/220 | 451 / 52 | 8/8 | 4/4 |

EF Core thực thi LINQ và ánh xạ đối tượng. Dapper mở danh sách thành tham số, dùng `GetRowParser<T>` trên chính reader để tạo record hoặc scalar. Cả hai dùng SqlClient 6.1.8. Tedious dùng driver TDS độc lập trên Node.js 24.22.3. Cả hai chặng dùng TLS. Tắt pooling bên client và MARS. Mỗi lệnh trả tối đa một tập kết quả. Các số trên đo tập nghiệp vụ tổng hợp, chưa thể quy đổi thành tỷ lệ thay thế SQL Server.

| Nghiệp vụ mới | Kiểm chứng trong từng nhóm 4 bộ bind × 3 client | Hàng theo biến thể mỗi client |
|---|---|---|
| R43 · Lọc danh sách ID | Danh sách rỗng, một ID, trùng, EF đệm thành 20 tham số | 0 / 1 / 3 / 9 |
| R44 · Tìm tiền tố | Huế, phân biệt chữ hoa, chuỗi rỗng và ký tự đặc biệt | 2 / 1 / 8 / 0 |
| R45 · Khác vùng | Giữ khách có vùng NULL theo câu EF thực phát | 5 / 7 / 9 / 9 |
| R46 · Any | Một hàng bit, kể cả khi kết quả là false | 1 / 1 / 1 / 1 |
| R47 · Count sau JOIN | Đếm dòng chi tiết, có đơn chưa có dòng | 1 / 1 / 1 / 1 |
| R48 · Phân loại đơn | CASE nhiều nhánh theo đúng thứ tự, nhánh NULL | 0 / 2 / 5 / 6 |
| R49 · Báo cáo theo khách | Nhóm sau JOIN, HAVING, OFFSET/FETCH, dùng lại tên tham số | 2 / 1 / 2 / 0 |
| R50 · Đếm đơn sau LEFT JOIN | Đếm đúng 0 khi chỉ có hàng bù NULL. Dapper và Tedious chạy thêm 8 lệnh COUNT có CASE | 0 / 1 / 4 / 9 |
| R51 · Trang đơn theo tiền tố | Khóa khách và đơn tạo thứ tự, ghép hai trang không mất hàng | 1 / 2 / 4 / 0 |
| R52 · Lọc giá | JOIN và decimal(12,2), kiểm giá trị trên dây theo cent | 2 / 1 / 1 / 0 |
| R53 · FirstOrDefault | Đơn cuối, khóa trước NULL, khách không có đơn | 1 / 1 / 1 / 0 |
| R54 · SingleOrDefault | TOP(2) không ORDER BY khi đủ khóa chính int, phân biệt tên rỗng, NULL và không có bản ghi | 1 / 1 / 1 / 0 |

[Chi tiết R01–R42](../g9.6/results.md#kết-quả-từng-nghiệp-vụ) · [Đáp án mới](cases.json) · [Lệnh EF](commands.jsonl) · [Lệnh hai client còn lại](../../tests/clients/orm/commands97.json)

Ví dụ, R51 nối hai trang theo tiền tố `Huế` cho các cặp `(2,102)`, `(2,103)` và `(4,106)`. Đây là lệnh provider gửi trong R51.01. Cột Name cần quyền `prefix = "ordinal"`. Các bind là `Huế%`, 0 và 1.

```sql
SELECT [c].[Id] AS [CustomerId], [o].[Id] AS [OrderId]
FROM [dbo].[Customers] AS [c]
INNER JOIN [dbo].[Orders] AS [o] ON [c].[Id] = [o].[CustomerId]
WHERE [c].[Name] IS NOT NULL AND [c].[Name] LIKE @prefix_startswith ESCAPE N'\'
ORDER BY [c].[Id], [o].[Id]
OFFSET @p ROWS FETCH NEXT @p2 ROWS ONLY
```

[Quy trình](flows.json) F01 truyền ID và tên thực trả về vào lệnh truy vấn trang. F02 nối kiểm tồn tại, đếm dòng, lấy đơn cuối và phân loại. F03 đi từ báo cáo nhóm đến giá và trang kế. F04 dùng danh sách khách, bộ lọc vùng, số đơn bằng 0 và tên rỗng. Mỗi lần chạy mở một phiên riêng. Tổng 51 bước với 27 liên kết. Nếu có lỗi, bộ chạy ghi các bước bị chặn, dừng phiên đó, tiếp tục quy trình độc lập rồi báo lỗi chung. [Các thử nghiệm sửa dữ liệu](../../tests/test_g97.py) kiểm trường hợp thiếu, lặp, đảo thứ tự, đổi kiểu hoặc ô nguồn.

## Các bước ghép

| Bước | Bản ghi | EF / Dapper / Tedious đạt trên 48 ca mỗi client | Tổng | Phạm vi |
|---|---|---:|---:|---|
| Nền | [G9.6](../evidence/g9/226528c/g9.7/base97.json) | 18 / 23 / 23 | 64 | Release `b33ee2c`, format 6, 516 + 16 cũ |
| S0 | [0a457c8](../evidence/g9/226528c/g9.7/development/s0.json) | 18 / 23 / 23 | 64 | Snapshot v7 trước khi mở cú pháp, giữ kết quả G9.6 |
| S1 | [f5e9aad](../evidence/g9/226528c/g9.7/development/s1.json) | 24 / 28 / 28 | 80 | IN và CASE |
| S2 | [b773206](../evidence/g9/226528c/g9.7/development/s2.json) | 32 / 36 / 36 | 104 | Tiền tố trên bảng đơn và JOIN |
| S3 | [afcf522](../evidence/g9/226528c/g9.7/development/s3.json) | 40 / 44 / 44 | 128 | Any và Single |
| S4 | [ac4b7bb](../evidence/g9/226528c/g9.7/development/s4.json) | 48 / 48 / 48 | 144 | Nhóm sau JOIN, chạy lại 516 + 16 |
| S5 | [ac4b7bb](../evidence/g9/226528c/g9.7/development/s5.json) | 48 / 48 / 48 | 144 | 12 quy trình trên cùng binary S4 |
| S6 | [226528c](../evidence/g9/226528c/g9.7/matrix97.json) | 48 / 48 / 48 | 144 | Release sạch, ghép 516 + 144, CTE, quy trình và 8 lần đếm lại |

`revision` ghi checkout chạy client, `sha256.gateway` nhận dạng binary. Ở nền, client `7a2e815` gọi Release G9.6. S0 dùng binary phát triển `549afc6` trước phần quan sát lab, harness ở `0a457c8`. S1–S3 và S5 chỉ tập trung vào ca mới. S6 là lần nghiệm thu. Khác biệt v6 giữa các client đến từ 12 ID được đệm trên EF và COUNT có CASE ở R50.

## Các phép kiểm ngoài mẫu 660

- [RPC v7](../evidence/g9/226528c/g9.7/rpc97.json) và [v6](../evidence/g9/226528c/g9.7/rpc97v6.json) dùng build `catalog-lab` riêng. Mỗi format nhận 142 RPC, hai SQLBatch, 265 đối số. Trên v7 khớp 371 slot PG. Kiểm cả SQL, kiểu, thứ tự, giá trị và vai trò. Kiểm byte với NOCOUNT và cờ metadata dùng executor giả, tách khỏi lượt qua PG thật.
- [COMPOSE-97](../evidence/g9/226528c/g9.7/compose97.json) đổi tên logic, tên vật lý, ID và dữ liệu. 16 ca gồm 10 lần so đúng với PG và sáu lần từ chối. Có cả khóa chính ghép và CASE với cùng khai báo `@v int` nhận 7, NULL, 0.
- [REJ-97](../evidence/g9/226528c/g9.7/rejections.json) gồm 14 ca ngay cận hợp lệ, 22 lỗi 50001 trước PG và 22 câu phục hồi thành công ngay sau lỗi trên cùng phiên. Kiểm 16/17 và 20/21 IN, CASE 4/5, 32/33 slot, token, độ sâu, số nút, nguồn, khóa, TOP, COUNT và trang.
- [PG-97 và CACHE-97](../evidence/g9/226528c/g9.7/pg97.json) kiểm chín loại thay đổi và khôi phục, OID, vị trí cột, khóa, hủy, timeout và thay đổi dữ liệu sau prepare. Có 30 điểm rỗi không giữ khóa. Không còn phiên PG khi kết thúc.
- [LIFE-97 và TEXT-97](../evidence/g9/226528c/g9.7/life97.json) kiểm 19 ca tiền tố, chờ khóa, hủy, mất kết nối, giới hạn 1.000/1.001 hàng và 1 MiB. Lỗi muộn 50002 yêu cầu bỏ cả tập đã nhận. Ba reload bị từ chối, hai lần công bố thành công.
- [Format 6 trên G9.7](../evidence/g9/226528c/g9.7/format6.json) và [quay lại G9.6](../evidence/g9/226528c/g9.7/rollback97.json) chạy lại các lệnh cũ và mới. Kiểm riêng trạng thái từ chối, metadata, từng hàng và thứ tự, không tự hạ format khi lệnh thất bại.

## Hồi quy

**REG-97 còn mở, 51/53 bước đạt.** Cả hai đường LOAD-01 dự kiến chênh lệch p95 tối đa 10 ms mỗi lượt ở truy vấn nhỏ. Mỗi lần chạy có chín lượt với 1, 5 và 10 client. Không có lỗi dữ liệu trong các lần đo, cả hai cấu hình đều vượt ngưỡng. [Lịch sử nguyên gốc](../evidence/g9/226528c/regression/checks.json) lưu mọi mã thoát. [Dữ liệu từng lần đo](../evidence/g9/226528c/g9.7/retries/) giữ cả lần chạy song song và các lần chạy riêng.

| Cấu hình | Số lượt vượt ngưỡng / 9 | Chênh lệch cao nhất (ms) |
|---|---:|---:|
| default 1, có job khác | 3 | 43,500 |
| default 2, chạy riêng | 1 | 16,940 |
| default 3, chạy riêng | 2 | 33,276 |
| default 4, giới hạn client và gateway trên CPU 1 và 2 | 2 | 28,069 |
| default 5, khôi phục CPU mặc định | 1 | 11,350 |
| [default 6](../evidence/g9/226528c/regression/legacy/load-default.json), chạy riêng sau hai image | 1 | 19,702 |
| [ci](../evidence/g9/226528c/regression/legacy/load-ci.json), chạy riêng, làm nóng 3 giây và đo 8 giây | 2 | 14,641 |

Không có đủ bằng chứng quy nguyên nhân cho môi trường hoặc thay đổi mã. Lần đo tách riêng vẫn có biến động. Dừng tại đây để bảo toàn kết quả. Cần chẩn đoán riêng LOAD-01 trên máy có tải nền ổn định, đo cặp G9.6/G9.7 cùng điều kiện trước khi kết luận về hồi quy tốc độ. Chưa niêm phong 53 bước, chưa đạt tiêu chí chung của mốc.

- [Rust](../evidence/g9/226528c/g9.7/features.json) đạt fmt, Clippy với cảnh báo là lỗi, 353 test ở cấu hình mặc định và 356 khi bật mọi tính năng. Hai tập này có phần chung, không cộng dồn. Đã gọi riêng 14 test cần runner phù hợp. Python đạt 77 test.
- G5 kiểm số phiên lúc quay lui chưa đạt ở lần đầu. Lần kế đạt, dọn xong sau 9,354 giây trong giới hạn 10 giây. Docker trùng cổng loopback khi dựng PG cho G7 quick. Chạy lại trên cổng được cấp mới đạt. Bộ quick G8.1 đạt 32 lượt không chấm điểm. Trên một triệu đơn, bốn trang không có Sort và kết quả khớp. Trên năm triệu khách hàng kiểm 22 giao dịch TLS.
- [Hai image × bảy format](../evidence/g9/226528c/g9.7/images.json) đạt 14/14. Image nguồn `sha256:2e2291679559…`, image ngoại tuyến `sha256:0821b101f318…`. Mỗi image trả đúng lần lượt 30, 84, 180, 324, 420, 516 và 660 lượt đọc. Từ format 5 mỗi ma trận có thêm 16 CTE. Format 7 kiểm cả 12 quy trình. Đối chiếu độc lập ID image qua hai profile tĩnh và các ca ứng dụng.
- Dùng `--evidence-only` để kiểm dữ liệu lưu trữ. Không có tùy chọn này, [trình kiểm](verify.py) báo hai lỗi LOAD-01 và trả mã 1. Mốc kế tiếp cần giữ nguyên hồ sơ lỗi khi đánh giá phần vận hành.

## Review và giới hạn

[Review kế hoạch `ff7e936`](https://github.com/OrgGem/posql/blob/ff7e936ad05cda8edc548932297dad68b105b088/REVIEW.md) khớp `5c7e8be`. Cả ba góp ý được đối chiếu trên nhánh nguồn. [ADR 0013](../decisions/0013-g97.md) ghi vị trí AST của ba dạng EXISTS, điều kiện kiểm miền trang độc lập và hành vi đệm tham số theo phiên bản EF Core. [Bộ thử Rust](dispatch.rs) và [kiểm biến đổi kế hoạch bên PG](../../crates/posql-postgres/src/catalog/read/tests.rs) kiểm các điều kiện đó. [Sổ review](../status.md#đồng-bộ-review-g97) tách trạng thái kế hoạch và từng nhánh code.

Để chạy riêng phép thử này, dùng `bash docs/g9.7/dispatch.sh` từ thư mục gốc có tài liệu và mã Rust của bản ghép. Khi đã checkout sạch `226528c` theo [runbook](runbook.md), chạy `bash "$repo/docs/g9.7/dispatch.sh"` trong thư mục ứng viên.

Rà soát chéo bản `d464ec0` phát hiện cờ NULL của CASE và khóa cache có thể thay đổi theo giá trị bind. B `ffeaa4d` và C `58e49ca` tách vai trò hằng và tham số, kiểm lại khi giá trị thay đổi. D bổ sung ánh xạ Dapper thật, truy vấn đối chiếu COUNT có CASE và phục hồi khi một quy trình lỗi. A đối chiếu thêm nguyên văn lệnh của hai client độc lập với EF.

- Gateway chỉ đọc. Chưa có SaveChanges, transaction chủ động, migration, thủ tục, MARS hoặc hỗ trợ mọi mẫu Include, truy vấn lồng và LIKE. Tiền tố so theo ordinal, không chuẩn hóa Unicode. Tedious dùng số JavaScript khi truyền decimal, đã so chuỗi hai chữ số lẻ và giá trị cent trên dây cho R52. Chưa suy rộng sang mọi precision và scale.
- Nếu mã nội bộ xóa toàn bộ `read` của một số kế hoạch chiếu cột không trang, adapter có thể nhận nhầm là cấu trúc cũ. SQL và chứng cứ do compiler Rust tạo cùng nhau. Client TDS không tự sửa kế hoạch. [Giới hạn và việc tiếp theo của C](../streams/c-postgres.md#bàn-giao-g97).
- [BENCH-96](../g9.6/comparisons.md) vẫn mở. Không chạy BENCH mới, PERF-08, `screen` hoặc lịch 207 đường. Chưa đối chiếu với SQL Server thật hoặc lưu lượng ứng dụng. Q-01, Q-03, Q-04 và staging 0/11 vẫn mở.
