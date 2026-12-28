# G9.6 · Nghiệm thu từng trang và từng client

[Giới hạn kế hoạch](../g9.6.md#giới-hạn-kế-hoạch-và-review) · [ADR 0012](../decisions/0012-g96.md) · [32 ca](cases.json) · [SQL do provider sinh](linq.md) · [Đối chứng PG](fixture.md) · [BENCH-96](performance.md)

## Tiền kiểm trên nền G9.5

Kết quả ngày 27-12-2026 tại nền `0d711ea`. Ngày 28-12 đã kiểm lại cùng [bộ chức năng đầy đủ](results.md) và [bộ đo riêng](comparisons.md). Từ gốc repo ở nhánh kế hoạch, dùng Linux, Rust 1.95.0, jq, .NET 10.0.405, cache Cargo và NuGet theo lockfile, Python 3.11+, Docker có `postgres:17-bookworm` 17.12. Chạy từng bước riêng, không trỏ đến PostgreSQL người dùng.

```bash
bash docs/g9.6/preflight.sh
python3 -B docs/g9.6/recheck.py
python3 -B docs/g9.6/check_scales.py
```

| Kiểm tra đã thực hiện | Kết quả | Phạm vi chứng minh |
|---|---|---|
| [LINQ chặn trước khi đọc](linq.cs) | 32/32 lệnh, 12 dạng, 76 tham số int | SQL và bind của EF Core SQL Server 10.0.6, chưa đi qua TDS |
| [Rust](preflight.rs) qua [script](preflight.sh) | Cả 32 lệnh có trang bị từ chối đúng `Unsupported SELECT feature` ở v5. 32 đối chứng không trang dịch được. Lớn nhất 73 token | Có cả vế dương và âm. Với R40, bỏ cả lớp bọc SELECT của EF khi dựng đối chứng dương. Đây là kết quả của v5, không yêu cầu v6 từ chối |
| [PG độc lập](recheck.py) | 32/32, 52 hàng, 8 tập rỗng. Duyệt thêm 31 trang | So tập kết quả chốt với SQL PG viết riêng và lát cắt trong mỗi snapshot thử |
| [Cỡ đo](check_scales.py) và [lịch](bench.toml) | 33/33 lần đọc, 5.430 hàng. Rust tính 937 lượt dự kiến trên 12 hồ sơ | Chỉ xác nhận dữ liệu và cách đếm lịch. CLI chưa hỗ trợ `g96:`. Không chấm p95 |

## Ma trận cần đạt

- **BASE-96**. Từ worktree sạch riêng tại `0d711ea` (trình kiểm ghim mã nguồn), xác minh lại [G9.5](../g9.5/runbook.md#kiểm-ngoại-tuyến) gồm 17 hồ sơ. Lưu cùng Release G9.5 và SHA-256 trong lịch. Trên v5 dùng binary cũ và mới chạy lại 420 + 16, cả hai từ chối 96 ca trang mới với 50001. Trên v6 S0 giữ nguyên đầu ra của 420 + 16 và khóa trường hợp chưa hỗ trợ. Không dùng kết quả bộ phân tích cú pháp làm kết quả TDS.
- **APP-96**. R01–R34 có 140 bộ bind. Thêm R35–R42 × 4 bộ = 172 bộ trên một client. Mỗi client cần 340 hàng, 43 tập rỗng, 42 nghiệp vụ. EF Core LINQ, Dapper và Tedious có tổng **126 tổ hợp, 516 lần đọc**. Dùng hai database theo [fixture](fixture.md). Ngoài 516, chạy 16 CTE T1/T2 ở Dapper và Tedious. Các ca phụ, lỗi dự kiến và lần chạy lại không cộng vào mẫu số.
- EF dùng LINQ, gọi `ToListAsync()`, lưu CommandText thực thi và loại, giá trị, thứ tự tham số qua interceptor. Kiểm đúng một lệnh mỗi ca, không lọc hoặc cắt lại phía client. Dapper và Tedious viết lệnh tham số hóa riêng, dùng tên `@n`, `@skip`, `@take`, `@afterId`, `@afterLine` theo vai trò. Dùng trực tiếp DISTINCT cho R40 trên hai client này. Tedious còn chạy lại lớp bọc EF ngoài ma trận. Khóa EF 10.0.6, Dapper 2.1.66, SqlClient 6.1.8 và Tedious 18.6.1. MARS tắt.
- **RPC-96**. Dapper và Tedious luôn tách skip/take kể cả khi bằng nhau. Số tham số logic cho 32 ca mỗi client là `4 × (2 + 3 + 2 + 2 + 3 + 2 + 3 + 3) = 80`. EF gộp bốn lần còn 76. Quan sát riêng **236 tham số int** mới qua `catalog-lab`, không tính tên câu lệnh, chuỗi khai báo hay hằng trong SQL. Kiểm `INTN 0x26`, MaxLen 4 và giá trị little-endian. Lặp bằng Release không bật chẩn đoán. Đối chiếu cả tên, kiểu, giá trị và vị trí slot PG, không chỉ tổng số.
- **META-96**. Kiểm nhãn và thứ tự theo [queries](cases.json), các cột đều là int. R36.OrderId, R37.PriorId, R38.PaymentId, R39.Orders và R40.PreviousOrderId nullable trong metadata. COUNT(*) của R39 luôn có giá trị trong hàng trả về. Các cột khác NOT NULL. Kiểm byte COLMETADATA, ROW, NULL, DONE trên SQLBatch, DONEINPROC/DONEPROC và trạng thái trả về của RPC. Chạy NOCOUNT cả hai trạng thái, lấy số hàng của trang thực trả, không lấy số trước khi bỏ qua. Không rò cột chỉ dùng cho sort. Kiểm riêng `[[null]]` và `[]` trên R40.

## Ca bắt buộc ngoài ma trận

| Mã và chủ trì | Thao tác | Kết quả kiểm |
|---|---|---|
| ORDER-96 · B/C | Xóa LineNo của R35, CustomerId của R36, Id ngoài R37, PaymentId của R38. Thử thiếu khóa cuối của nhóm hai cột, DISTINCT hai cột, PK gốc của R41. Đưa đẳng thức FK vào OR hoặc WHERE | Từ chối trước PG. Đẳng thức bắt buộc INNER được dùng thay đại diện. LEFT và tên trùng không cho phép suy khóa |
| JOIN-96 · B/C | Đổi alias, đảo hai vế đẳng thức, khóa không chiếu, thay trường hợp cạnh trái không khớp. Thử RIGHT, FULL, CROSS và tích Descartes với trang | INNER và LEFT hợp lệ giữ đúng bội số, cột bù và cột ẩn. Các dạng ngoài hợp đồng bị từ chối. R38 cho bốn hàng của đơn 101, chia giữa hai trang |
| SEEK-96 · B/D | Mốc trong đơn, cuối đơn, đơn thiếu dòng, mốc ngoài miền dữ liệu, điều kiện OR/AND có ngoặc. Đọc cùng đoạn qua biến thể O42 | Không lặp hàng neo. Đổi LineNo làm thay kết quả. Không thay ngầm OFFSET bằng keyset |
| GROUP-96 · B/C | HAVING bằng, trên và dưới ngưỡng, khóa nhóm có NULL, nhiều khóa, không nhóm, ORDER BY COUNT(*), COUNT tràn mô phỏng | Trang sau nhóm, đúng metadata. Từ chối aggregate không có khóa nhóm và thứ tự ngoài phạm vi. Tràn không bọc số |
| WRAP-96 · B/D | So R40 trực tiếp và dạng bọc. Thử alias khác, hai cột chuyển nguyên, bỏ/đổi/nhân đôi cột, nguồn không xuất, thêm WHERE ngoài, TOP trong, lớp thứ hai, alias đổi tên cột, hàm, hint | Chỉ lớp đồng nhất đúng hợp đồng qua được. Không đọc cột bị ẩn. Không tạo occurrence vật lý giả hoặc phối hợp relation với scoped |
| SCOPE-96 · B/C | EXISTS và NOT EXISTS. Lặp tên bind giữa con và gốc, kiểm slot hằng. Thử trang trong con, TOP/ORDER BY trong con, IN, scalar, CTE và set kèm trang | Chỉ cắt ở gốc hợp lệ. Kiểm riêng hằng `1`, tên dùng lại, cạnh tương quan, kiểu và quyền nguồn con kể cả không khớp |
| LIMIT-96 · A/B | Với từng miền hợp lệ, dùng cả TOP và OFFSET/FETCH qua bind lẫn SQLBatch. TOP 0/1/1.000/1.001, FETCH 0/1/1.000/1.001, OFFSET 0/2.147.483.647/2.147.483.648. NULL, âm, sai kiểu, tên thừa/thiếu/trùng và chia sẻ tên có giá trị 0 | TOP 0 trả trang rỗng có metadata, FETCH 0 lỗi kể cả dùng chung với OFFSET. OFFSET cực đại hợp lệ không tràn. Thiếu ORDER BY, PERCENT, TIES, thiếu ROWS/ONLY, LIMIT và vị trí DISTINCT sai bị chặn. Kiểm tại cận và vượt một cho từng ngân sách ADR tại lớp có thể chạm cận |
| MAP-96 · B/C/D | Giữ ID khi đổi tất cả tên vật lý sang tên cần trích dẫn. Chạy 516 + 16 trên cùng binary. Lặp với một mapping khác ID và alias ở ca đại diện từng miền. Thử ID trùng, thiếu PK, sai FK, sai role và format lạ | Không phụ thuộc tên mẫu hoặc mã R. Tệp lỗi không công bố. Tại startup lỗi thì không có listener phục vụ TDS |
| PG-96 · C | Đổi quyền của bảng chỉ xuất hiện trong EXISTS, khóa sắp xếp ẩn, PK/FK, typmod, attnum, bảng kế thừa, OID. Trong test Rust sửa độc lập occurrence, loại cạnh, vị trí slot, khóa nhóm và nguồn đầu ra | Từ chối kế hoạch sai trước metadata, kể cả TOP 0 hoặc OFFSET quá tập. Kiểm lại ở lần prepare và cache hit, không lộ SQL, tên PG hoặc dữ liệu đăng nhập |
| CACHE-96 · C | Một phiên đổi bind, đổi thứ tự tham số RPC, chuyển 2 slot thành 1 rồi trở lại, TOP sang OFFSET, ASC sang DESC, vế nullable, occurrence, kiểu, epoch và OID. Đổi DISTINCT trực tiếp sang lớp bọc có cùng đầu ra | Tách hai dạng ở khóa cache. Ghi rõ prepare/hit theo khóa [ADR](../decisions/0012-g96.md). Đổi giá trị hợp lệ không làm sai kết quả. Không giữ cache qua thay đổi chữ ký, schema hoặc quyền |
| WALK-96 · D | Mỗi client lặp [31 trang](fixture.md#duyệt-hết-kết-quả) trên dữ liệu cố định. So theo thứ tự với truy vấn đủ. Lặp riêng sau thao tác chèn/xóa bằng admin ở giữa hai request | 93 lần đọc bổ sung, không thiếu, trùng hoặc đảo khi cố định. Với dữ liệu đổi, so từng trang với snapshot tương ứng, ghi ví dụ lệch OFFSET. Không yêu cầu snapshot xuyên phiên |
| STREAM-96 · A/C | Tập lớn hơn 1.000 hàng, lấy đúng 1.000 và trang cuối. Chạy thêm câu không trang 1.001 hàng, cận 1 MiB ±1 byte bằng đường chiếu rộng có sẵn. Hủy khi chờ khóa, khi chạy PG, lúc gửi TLS chậm, đóng client | Phân biệt cỡ trang không hợp lệ với tràn trong lúc truyền. Kiểm lỗi sớm và muộn, ATTENTION và dọn theo hợp đồng cũ. Không rò phiên, transaction hoặc khóa |
| LIVE-96 · A/C | Đang đọc thì SIGHUP cùng tệp, đổi nhãn hợp lệ, tệp lỗi và đổi đồ thị. Giữ phiên cũ, mở phiên mới, chạy SIGTERM lúc reload | Snapshot cũ không trộn với mới, không ghi đè epoch bằng tệp lỗi. Dọn mọi kết nối quá thời gian cho phép, kiểm readiness và cổng loopback |
| BACK-96 · D | Rút phiên v6, dừng gateway, thử binary G9.5 với v6, khởi động lại binary gốc với v5 trên cùng hai database | Readiness 503 lúc rút, ngừng tiếp nhận. Bản cũ từ chối v6, lên v5 đọc đủ 420 + 16. So OID, hash dữ liệu, quyền và schema trước/sau |

**Phân loại lỗi.** Cú pháp, kiểu, bind hoặc miền trang không hợp lệ trên request hợp lệ trả 50001 trước khi tăng `queries_started`, không có hàng, tiếp theo thử một lệnh hợp lệ. Gói hỏng đi theo chính sách đóng kết nối TDS. Lỗi PG và vượt trần khi đang thực thi dùng 50002 đã làm sạch. Với lỗi sau hàng đầu, loại bỏ toàn kết quả dở và tuân theo trạng thái đóng phiên của gateway. Hủy có đường ATTENTION riêng, không tính là lỗi biên. Ghi bộ đếm và số phiên PG trước và sau mỗi ca.

## LAB-96 và bàn giao

1. D ghép tuần tự theo [S0–S6](../g9.6.md#trình-tự-ghép). Mỗi bước chạy lại các ca đã mở, giữ phần chưa giao ở trạng thái từ chối. Đổi mã trên đường chạy thì khóa lại SHA và kiểm lại. Trước S6 dùng [runbook G9.5](../g9.5/runbook.md) làm nền, bổ sung lệnh v6 và fixture mới.
2. Trên SHA sạch chạy fmt, Clippy workspace mọi target và feature với `-D warnings`, Rust mặc định và mọi feature, doctest, Python, mọi test cần fixture riêng. Giữ hai profile tĩnh, 53 bước G8.1 đến `seal`. Không gọi `screen`. Kiểm v1–v6 lần lượt 30, 84, 180, 324, 420, 516 lần đọc. Chạy thêm 16 CTE trên v5 và v6. Chạy cả image source và offline theo ID. Ghi riêng build chẩn đoán. Không lấy kết quả có bật profiling để đo.
3. Lưu `docs/evidence/g9/<sha>/g9.6/` gồm manifest, SHA-256 của nguồn, binary, driver, công cụ, lịch, dữ liệu lab, `matrix96.json`, `rpc96.json`, `walk96.json`, `guards96.json`, `pg96.json`, `stream96.json`, `reload96.json`, `back96.json`, `images.json`, hồ sơ `bench/` và liên kết tới `regression/`. Lưu các lần thử lỗi và phương án khắc phục. Chỉ dữ liệu tổng hợp, không mật khẩu, khóa riêng hoặc SQL ứng dụng thật.
4. Mỗi ca lưu driver, ID, trạng thái, tham số có kiểu, kiểu cột, NULL, số hàng, dấu vân tay các hàng theo thứ tự, DONE/lỗi và bằng chứng dọn. Cho 96 ca R35–R42, băm SHA-256 của toàn mảng hàng theo thứ tự, JSON UTF-8 với ô int hoặc null, không khoảng trắng. 420 ca cũ và CTE giữ cách đối chiếu theo từng kiểu đã chốt, bảo toàn số thập phân, thời gian, GUID, nhị phân và chuỗi. Trình kiểm độc lập tính lại từ fixture. Bản sao sai thứ tự, thiếu hàng, lặp ID, đổi NULL thành rỗng, thay bind dùng chung, thay image, đổi baseline hoặc cắt mẫu rồi tính lại checksum đều phải bị từ chối.
5. Kiểm từ clone sạch. Bàn giao riêng kết luận chức năng, [hiệu năng](performance.md), review theo SHA, giới hạn G9 và staging. Thiếu bằng chứng bắt buộc hoặc review đúng SHA còn lỗi chặn thì không ký đạt phần tương ứng.
