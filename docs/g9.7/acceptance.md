# G9.7 · Kiểm chức năng từ ứng dụng đến PostgreSQL

[Giới hạn và chủ trì](../g9.7.md#giới-hạn-kế-hoạch-và-review) · [ADR 0013](../decisions/0013-g97.md) · [Đầu vào đã ghim](inputs.sha256) · [Đáp án](cases.json) · [Các quy trình](flows.json)

[Kết quả S0–S6](results.md) · [Chạy lại từ checkout sạch](runbook.md) · [Kiểm ngoại tuyến](verify.py)

## Tiền kiểm đã chạy trên G9.6

Ngày 28-12-2026, trên nhánh kế hoạch từ `4d6ab34`, gateway Release G9.6 từ `b33ee2c`. Hai commit có cùng nội dung `crates/`, `tests/` và lockfile Rust. Dùng bảy bảng từ [fixture95](../../tests/clients/orm/fixture95.py), [catalog v6](../../crates/posql-catalog/src/lab-v6.toml), PostgreSQL 17.12 tạm. Mọi giá trị ở đây là dữ liệu tổng hợp.

| Lớp đã kiểm | Kết quả và giới hạn |
|---|---|
| [EF Core 10.0.6](linq.cs) | Chặn `ReaderExecutingAsync`, đọc [48 DbCommand](commands.jsonl) và so từng byte. 16 dạng SQL, 93 tham số gồm 81 int, 8 nvarchar(50), 4 decimal(12,2). Đây là tham số của provider trước khi đóng gói TDS |
| [Compiler Rust v6](preflight.rs) | [18/48 dịch được](compiler-v6.jsonl), 26 lỗi `Unsupported SELECT feature` và 4 lỗi thiếu thứ tự cho TOP. Lớn nhất 65 token. Kiểm đúng thứ tự 17 bước và 9 liên kết trên fixture, chưa chạy quy trình liên hoàn |
| [Đối chứng PG](recheck.py) | 48/48 đáp án, 111 hàng và 9 tập rỗng. SQL viết riêng, đọc bằng `posql_reader`, lấy lát cắt R49/R51 bên ngoài PG, giữ thứ tự và so cả kiểu JSON |
| [EF thực thi qua TDS](baseline.py) | Một kết nối TLS, MARS và pooling tắt. 18 trả đúng kết quả, 30 trả 50001, kiểm ID khớp compiler. Số lần vào executor tăng một cho từng ca thành công và không tăng cho từng ca bị từ chối. Hết phiên PG sau khi đóng client, gateway còn sẵn sàng |

### Cách tái lập

Chạy từ gốc checkout kế hoạch. Cần Bash, jq, sha256sum, Rust 1.95.0, .NET SDK 10.0.405, Python 3.11+, OpenSSL, cache Cargo và NuGet theo lockfile của [client EF](../../tests/clients/orm/efcore/PoSQL.Orm.csproj). Hai bước PG cần Docker cục bộ với image `postgres:17-bookworm` 17.12 đã có sẵn, không dùng database của người dùng. Xem [môi trường G9.6](../g9.6/runbook.md#chuẩn-bị-lab-mới). Không cần SQL Server.

```bash
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1
bash docs/g9.7/preflight.sh
python3 -B docs/g9.7/recheck.py
# G96_BINARY là đường dẫn tuyệt đối tới bản Release G9.6 đã xác minh.
python3 -B docs/g9.7/baseline.py --binary "$G96_BINARY"
```

[preflight.sh](preflight.sh) chạy ngoại tuyến, không mở cổng. Hai bước sau tự tạo và thu hồi PG riêng. Bước cuối chỉ nhận binary có SHA-256 `886f10f4a4607d20cae90280d54db5448d52c3dea535b8f1ea8964a0b67469d6` trong [hồ sơ G9.6](../evidence/g9/b33ee2c/g9.6/steps.json). Khi cần dựng lại, dùng worktree sạch tại `b33ee2cbcd3522b16ab60392056aafdc135633d8`, target trống riêng và thiết lập build ở runbook trên. Chạy `cargo build --offline --locked --release --bin posql-server --example pg_load --example sales_load --example compiler_sql --example response_bench`. So SHA trước khi dùng `target/release/posql-server`. Khác hash thì ghi rõ đối chứng chưa xác minh, không thay hash gốc. Kiểm độc lập SQL và kết quả PG vẫn chạy được.

## Lệnh ORM và kết quả phải giữ

Mỗi dòng có bốn biến thể `.01` đến `.04`. Cột v6 chỉ tính EF Core trên Release G9.6. Cột cuối mô tả điều cần chứng minh ở v7. Các trường trả về là int trừ Name và bit ở R46. ID, tham số logic và hàng chính xác có trong [cases.json](cases.json). Các tham số sau khi provider biến đổi nằm trong [commands.jsonl](commands.jsonl).

| ID | LINQ và số hàng theo bốn bộ bind | v6 | Đối chiếu ở v7 |
|---|---|---|---|
| R43 | Contains, 0/1/3/9 | 2/4 | Rỗng thành `0 = 1`, một giá trị thành `=`, năm mục có ID trùng, 12 mục thành 20 bind với tám bản sao bổ sung của 102. Không nhân hàng |
| R44 | StartsWith, 2/1/8/0 | 0/4 | `Huế` khớp cả tên có khoảng trắng cuối, `hu` chỉ khớp `huế`, tiền tố rỗng lấy cả tên rỗng và loại NULL, `%_[` là dữ liệu |
| R45 | RegionId khác vùng, 5/7/9/9 | 4/4 | Điều kiện `<> OR IS NULL` của EF giữ khách không có vùng |
| R46 | AnyAsync, 1/1/1/1 | 0/4 | true, true, false, false. Kết quả luôn đúng một hàng bit, không có tên cột tự thêm |
| R47 | CountAsync sau INNER JOIN, 1/1/1/1 | 4/4 | 3, 3, 0, 0. Đếm dòng hàng, kể cả trường hợp có đơn nhưng không có dòng |
| R48 | CASE nhiều nhánh, 0/2/5/6 | 0/4 | NULL → 0, nhỏ hơn pivot → 1, còn lại → 2. Pivot đứng trước n trong lệnh EF |
| R49 | JOIN rồi GroupBy, Having, Skip và Take, 2/1/2/0 | 0/4 | Hai nhóm đầu đều đếm 3. Sau khi bỏ hai nhóm còn khách 4 có một dòng. Bộ .02 dùng chung `@p` cho skip và take |
| R50 | LEFT JOIN rồi đếm có điều kiện, 0/1/4/9 | 0/4 | Ở .04 năm khách cuối có số đơn 0. Phân biệt hàng bù NULL với đơn thật |
| R51 | StartsWith trên JOIN có trang, 1/2/4/0 | 0/4 | Nối .01 với .02 theo hai khóa phải ra (2,102), (2,103), (4,106) |
| R52 | JOIN với lọc giá, 2/1/1/0 | 4/4 | So sánh chính xác 0.00, 9.99, 0.10. Tránh chuyển qua float khi đọc giá hoặc bind |
| R53 | FirstOrDefaultAsync, 1/1/1/0 | 4/4 | Đơn cuối theo Id giảm. Đơn 105 có PreviousOrderId NULL. Khách 99 không có bản ghi |
| R54 | SingleOrDefaultAsync, 1/1/1/0 | 0/4 | TOP(2) theo PK. Khách 1 có tên NULL, khách 7 có tên rỗng, khách 99 không tồn tại |

## Ma trận khi triển khai

1. **BASE-97**. Ghim SHA ứng viên, hash binary, catalog, cấu hình TLS, fixture và từng client. Đối chiếu mã nguồn G9.6, [xác minh hồ sơ cũ](../g9.6/runbook.md#kiểm-ngoại-tuyến). S0 chạy đủ 48 ca mới mỗi client trên v6 ở binary gốc và ứng viên. So từng trạng thái thành công, từ chối dự kiến hoặc sai lệch. Chạy lại cả 516 + 16. Kiểm riêng v7 trong từng bước, không tự chuyển format khi câu thất bại.
2. **APP-97**. EF Core SQL Server 10.0.6 và Dapper 2.1.66 cùng dùng SqlClient 6.1.8. Tedious 18.6.1 là driver độc lập. TLS cả hai chặng, MARS tắt, đúng một lệnh cho từng ca. EF chạy LINQ tới terminal API và kiểm cả đối tượng được tạo. Cấm thay LINQ bằng SQL tay hoặc lọc, sắp xếp, cắt trang lại trên client. Dapper và Tedious viết lệnh độc lập cùng nghiệp vụ, cùng thứ tự và dữ liệu, kiểm metadata riêng theo lệnh. Dapper dùng mở rộng `IN @ids` với danh sách có phần tử, tách nhánh SQL có `0 = 1` cho danh sách rỗng. Chưa hỗ trợ mọi cách Dapper tự viết lại danh sách rỗng. Tedious khai báo tham số tường minh. Hai client có thể dùng COUNT(cột) ở R50, thêm phép thử lại dạng CASE của EF ngoài mẫu số.
3. Mỗi client cần **54 nghiệp vụ, 220 biến thể, 451 hàng, 52 tập rỗng** gồm 172 + 48 biến thể, 340 + 111 hàng, 43 + 9 lần rỗng. Tổng ba client là **162 tổ hợp**, **660 lần đọc** gồm 516 cũ + 144 mới. Chỉ đạt một tổ hợp khi mọi bộ bind đúng. Giữ **16 CTE** T1/T2 trên Dapper và Tedious riêng. Không cộng ca lỗi, lần thử lại, kiểm PG, quy trình hay truy vấn chỉ qua parser.
4. **RPC-97**. A bổ sung quan sát trong build `catalog-lab` ngay sau giải mã, trước compile, kể cả câu bị từ chối và SQLBatch không tham số. [Quan sát cũ](../../crates/posql-server/src/paging_lab.rs) chỉ dành cho RPC phân trang kiểu int. So trong bộ nhớ tên, loại, thứ tự, giá trị, khai báo, rồi so slot PG và vai trò sau compiler. Chỉ ghi mã ca và kết quả, không log SQL, dữ liệu hay bí mật trong dịch vụ. Tách số DbCommand, RPC và SQLBatch. Kiểm lại ứng viên Release không có quan sát lab.
5. **META-97**. So đúng nhãn, thứ tự, kiểu, nullable, độ dài và giá trị. Kiểm cột bù NULL, nvarchar tính theo UTF-16, bit và COUNT int. Đọc token COLMETADATA, ROW, DONE và chuỗi kết thúc RPC theo cờ của driver. Kiểm NOCOUNT hai chế độ, trường hợp RPC không yêu cầu metadata, kết quả rỗng và câu kế tiếp cùng phiên. So cả đối tượng EF, đối tượng Dapper và kiểu Tedious.

## FLOW-97 · Bốn quy trình

Mỗi quy trình mở một phiên, không tự kết nối lại giữa các bước. Chạy độc lập bằng cả ba client. Dùng [flows.json](flows.json) theo thứ tự, chỉ số hàng, cột và đối số bắt đầu từ 0. Đọc **giá trị thực trả về** từ bước trước, kiểm loại và truyền vào bước sau. Những đối số độc lập lấy từ fixture. Không lấy ô kỳ vọng thế cho ô thực. Đối chiếu đáp án sau mỗi lệnh. Nếu bước trước hỏng, ghi bước phụ thuộc bị chặn, dừng quy trình đó và chạy quy trình khác.

| Mã | Trình tự | Điều kiện liên kết |
|---|---|---|
| F01 | R44.01 → R54.02 → R51.01 → R51.02 | Lấy khách 2 từ kết quả tìm kiếm. Dùng tên đọc lại làm tiền tố cả hai trang. So toàn bộ ba cặp khóa |
| F02 | R46.01 → R47.01 → R53.01 → R48.03 | Khách 1 có đơn, có ba dòng hàng, dùng mã đơn cuối 105 làm cận phân loại |
| F03 | R49.01 → R53.02 → R52.03 → R49.02 | Chọn khách 2 từ nhóm thứ hai, lấy đơn 103 để lọc giá rồi chuyển trang, không lặp nhóm |
| F04 | R43.04 → R45.01 → R50.04 → R46.03 → R54.03 | Dùng ID 9 làm cận báo cáo. Khách 5 có số đếm 0 và Any trả false. Tra khách 7 từ bộ lọc vùng và giữ tên rỗng |

Yêu cầu 4 × 3 = **12 quy trình**, 17 × 3 = **51 bước**, 9 × 3 = **27 liên kết**. Kiểm bộ chấm bằng cách đổi một ô nguồn trên dữ liệu thử và yêu cầu phát hiện sai lệch, không cho qua nếu bỏ, lặp, đổi thứ tự bước hay thay bằng dữ liệu đã ghim.

## Kiểm ngoài ma trận

| Mã | Ca bắt buộc và điều kiện đạt |
|---|---|
| COMPOSE-97 · B/D | Dùng cùng binary với catalog lab thứ hai đổi tên logic, vật lý, ID và dữ liệu. Kiểm INNER JOIN có IN int và CASE ở phép chiếu, JOIN có điều kiện tiền tố và khóa trang, nhóm có HAVING và trang theo khóa, tra cứu PK int ghép. Mỗi nhóm có ít nhất một biến thể chưa có trong R43–R54 và một phản ví dụ. Đổi alias, thứ tự khai báo RPC, tham số cùng giá trị khác tên và thứ tự điều kiện AND. Kiểm cả SQLBatch có hằng int và RPC có tên. So PG viết riêng. Không có tên lab hoặc nhánh so chuỗi EF trong mã chạy |
| TEXT-97 · A/B/C | Trên dữ liệu phụ có kết quả dương với `%_[`, dấu gạch chéo ngược, emoji, khoảng trắng cuối, chuỗi dựng sẵn và dấu tách rời. Kiểm cận 50 và 51 đơn vị UTF-16, NULL, mẫu giữa chuỗi, thiếu ESCAPE, cột không có quyền tìm tiền tố, slot dùng lẫn với phép bằng. Gửi đúng → sai → đúng cùng SQL và phiên |
| REJ-97 · A/B | Kiểm 16/17 mục IN trên v6 và 20/21 trên v7, 4/5 nhánh CASE, 32/33 slot tính cả hằng, sát trần token, nút, độ sâu, nguồn và khóa. Thử TOP(2) theo FK, thiếu thành phần PK, OR, JOIN nhân hàng, gốc không FROM ngoài phép bit, COUNT có ELSE 0, thiếu khóa nhóm, cận NULL, OFFSET âm và FETCH 0. Ca từ chối hợp lệ trên dây trả 50001 trước PG. Câu hợp lệ kế tiếp phải chạy được |
| PG-97 · C | Sửa riêng một chứng cứ về slot, nguồn ẩn, khóa, nhóm, kiểu, nullable hoặc occurrence. Thử thu quyền dù `0 = 1`, mất PK/FK, đổi typmod, OID và attnum độc lập. Kiểm số đếm vượt int32 bằng thử chuyển kiểu tại biên. Không trả kết quả sai hay nội dung lỗi PG thô |
| CACHE-97 · B/C | Lặp cùng hình dạng với bind khác, đổi vai trò, quay lại câu trước, reload hợp lệ và thay nguồn. Kiểm reuse đúng khóa, xác minh lại quyền khi cache trúng. Luân phiên [] / false / 0 / NULL / chuỗi rỗng. So dữ liệu sau thay đổi có kiểm soát bằng kết nối dựng fixture độc lập |
| LIFE-97 · A/C | Hủy khi chờ khóa, đang truyền, hết hạn, ngắt TCP và tắt dịch vụ. Kiểm 1.000/1.001 hàng và giới hạn byte. Với lỗi muộn 50002 phải bỏ cả tập, không báo DONE thành công, rollback và không tái sử dụng phiên đã đóng. Không rò khóa hay phiên. Chạy lại một lệnh hợp lệ trên kết nối phù hợp |
| SNAP-97 · A/B/C | Khởi động và kiểm lại các format cũ, v7, format lạ. Reload tương thích không đổi quyền, mapping sai không được công bố. Thử hạ về v6 theo ADR, lặp ma trận cũ và mốc riêng từng client |
| REG-97 · D | Checkout sạch cùng SHA. Chạy fmt, clippy với cảnh báo là lỗi, unit và integration Rust gồm các test PG cần gọi riêng, test Python, ba client, profile tĩnh và [53 bước chức năng](../g9.2/runbook.md#nối-với-53-bước-chức-năng). Hai image nguồn và ngoại tuyến × format 1–7. Kiểm tương ứng 30, 84, 180, 324, 420 + 16, 516 + 16, 660 + 16. Các bước cũ dùng đúng đối chứng, không đổi hồ sơ cũ và không chạy lịch 207 đường |

## Báo cáo cần giao tại S6

D lưu manifest, bảng theo từng ca, bảng quy trình, ca âm, kiểm quyền, quay lui và hồi quy dưới `docs/evidence/g9/<sha>/g9.7/`. Ghi SHA đầy đủ, phiên bản client, digest catalog, hash fixture/binary, client, format, hình thức gửi, mã ca, trạng thái, số hàng, metadata, kết quả đối chiếu và loại lỗi. Với quy trình, thêm số bước, nguồn và đích của liên kết. Chỉ dùng dữ liệu lab. Mỗi ô có một trong bốn trạng thái đạt, sai, bị chặn, chưa chạy. Không bỏ ca thất bại khỏi mẫu số.

Trình kiểm ngoại tuyến phải phát hiện thiếu, trùng, sai ID, trộn SHA, sai kiểu, sai hàng, sai thứ tự hoặc mất liên kết. Báo cáo chức năng đứng đầu trang kết quả. Ghi riêng giới hạn ứng dụng, khác biệt ngữ nghĩa, review còn thiếu và việc của A/B/C/D. Chưa có tập truy vấn ứng dụng thật hay đối chiếu SQL Server, giữ staging 0/11. Hoãn PERF-08 và 207 đường.
