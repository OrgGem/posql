# G9.8 · Kiểm dữ liệu, quan hệ và giới hạn từ ứng dụng

[Giới hạn và đầu việc](../g9.8.md#giới-hạn-kế-hoạch-và-review) · [ADR 0014](../decisions/0014-g98.md) · [Đầu vào](inputs.sha256) · [Lệnh EF](commands.jsonl) · [Đáp án](cases.json) · [T-SQL độc lập](tsql.json) · [Quy trình](flows.json)

## Tiền kiểm đã chạy trên G9.7

Ngày 28-12-2026. Nền `72b5b58` cùng nội dung `crates/`, `tests/` và Cargo.lock với ứng viên G9.7 `226528c`. Dùng [catalog v7](../../crates/posql-catalog/src/lab-v7.toml) và [bảy bảng tổng hợp](../../tests/clients/orm/fixture95.py). Các kết quả dưới đây chỉ đánh giá điểm xuất phát.

| Lớp | Kết quả quan sát |
|---|---|
| [LINQ](linq.cs) | EF Core SQL Server 10.0.6, SqlClient 6.1.8. Đọc tại `ReaderExecutingAsync`, so từng byte 32 DbCommand, 8 dạng SQL và 40 tham số int. Đây là tham số trước khi đóng gói RPC |
| [Compiler Rust](preflight.rs) | [4/32 lệnh EF dịch được](compiler-v7.jsonl), 12 lỗi `Ambiguous output label`, 16 lỗi `Unsupported SELECT feature`. Lớn nhất 80 token. Sáu câu T98 đều bị từ chối. Kiểm 8 bước và 7 liên kết F05–F06 trên fixture |
| [Đối chứng PG](lab.py) | 32/32 ca, 91 kết quả gốc, 106 hàng phẳng, 7 lần rỗng. T98 có 6/6 đáp án với 28 hàng. Dùng role `posql_reader`, xếp hạng cha trước JOIN, đối chiếu đếm qua PK, đơn nhỏ nhất qua MIN. Đây là cách kiểm riêng cho fixture |
| [Nguồn cột qua tokio-postgres](origins.rs) | PG 17.12 trên loopback, `posql_reader` chỉ đọc, ép dùng generic plan. Kiểm 6 mô tả statement và 11 lần chạy gồm kết quả rỗng. R58 và R59 giữ OID bảng thật và số cột. Hai scalar R61 và R62 không có cột vật lý trực tiếp. Hai biến thể T98.02 giữ số đếm 2 và chọn đúng NULL rồi 5. Giữ phép kiểm này độc lập với TLS của gateway |
| [EF thực chạy qua TLS](lab.py) | Trên một phiên với MARS và pooling tắt, R61.01–04 trả đúng kết quả, 28 ca còn lại trả 50001. Kiểm bộ đếm executor sau từng lệnh, tổng tăng 4. Đóng phiên còn 0 kết nối reader, gateway vẫn sẵn sàng |

### Sửa sau review ngày 31-12-2026

- A/D dùng cùng một bản DLL cho thu lệnh ngoại tuyến và chạy qua TLS trong một lần gọi preflight. Đối chiếu cả hai với 32 lệnh đã ghim.
- D dựng quan hệ kỳ vọng trực tiếp từ fixture gốc trước khi so hàng phẳng. Bắt buộc phát hiện tách khách 1 thành hai đối tượng trong R56.02 và thay vùng vắng ở R60.02 thành đối tượng có hai trường NULL. Ghim cả 91 gốc, 106 hàng và bảy kết quả rỗng.
- B dùng số slot toàn câu theo [hợp đồng](../contracts.md#v015--chg-015). C kiểm thứ tự của khóa nullable bằng [Rust trên PG](origins.rs). Các ca biên chia theo [tầng](#giới-hạn-theo-tầng).

Tại thời điểm tiền kiểm, chưa chạy T98 qua TDS, Dapper và Tedious trên tập mới, tracking, F05–F06 liên hoàn hoặc bất kỳ mã v8 nào. [Các bước chạy v8](runbook.md) được ghi riêng. Kết quả compiler và PG riêng biệt không thay cho kiểm ứng dụng.

### Cách tái lập

Dùng Bash, jq, sha256sum, Rust 1.95.0, .NET SDK 10.0.405, Python 3.11+, cache Cargo và NuGet đúng [lockfile EF](../../tests/clients/orm/efcore/packages.lock.json). Hai lệnh lab cần OpenSSL, Docker cục bộ với `postgres:17-bookworm` đúng 17.12 đã có. Từ gốc checkout kế hoạch, chạy như sau.

```bash
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1
bash docs/g9.8/preflight.sh
# Thêm đối chứng PG và kiểm nguồn cột bằng Rust
bash docs/g9.8/preflight.sh --lab
# Bao gồm cả hai bước trên, thêm EF qua TLS trên binary G9.7 đã xác minh
bash docs/g9.8/preflight.sh --lab --binary "$G97_BINARY"
```

Mặc định [preflight.sh](preflight.sh) so hash, dùng nguồn gói ngoại tuyến, không mở cổng. Hai lệnh có `--lab` dùng Docker cục bộ. [lab.py](lab.py) tự thu hồi database tạm. Không truyền DSN ngoài. `G97_BINARY` là đường dẫn tuyệt đối tới Release từ [checkout sạch](../g9.7/runbook.md#chuẩn-bị-checkout-sạch) `226528c7160b77ceb41da6c3e57de531cf5cb4db`, SHA-256 `f0eeddce5ad76d11e18d1ca7bd681eb51a72923f6c7a4f097e0c59a93d787665`. Nếu bản dựng khác hash, ghi nhận đối chứng chưa xác minh, giữ nguyên hash gốc. Chỉ dùng dữ liệu và thông tin đăng nhập tạm trên loopback.

## Dữ liệu cần đạt

Biến thể theo thứ tự .01–.04. **Gốc** là số phần tử mà LINQ trả cho ứng dụng sau khi dựng quan hệ. **Hàng** là số dòng trong tập phẳng, kể cả dòng bù NULL. Lấy đúng thứ tự đã phát, không sửa bằng sắp xếp lại phía client. Cột v7 chỉ tính EF thực chạy. Các số gốc và hàng là đáp án PG đã kiểm cho mục tiêu v8.

| ID | Nội dung | Gốc | Hàng | v7 | Điều kiện phân biệt |
|---|---|---|---|---|---|
| R55 | Order.Include(Customer) | 0/1/4/6 | 0/1/4/6 | 0/4 | Đơn 102 và 103 cùng khách 2. Không gộp hai đơn |
| R56 | Customer.Include(Orders) | 0/1/4/6 | 0/2/6/8 | 0/4 | Khách 1 có [105,101], khách 5 và 6 không có đơn |
| R57 | Take rồi Include | 1/2/5/9 | 2/4/7/11 | 0/4 | Take(1) vẫn có hai đơn. Take(12) trả đủ chín khách |
| R58 | Skip/Take rồi Include | 1/2/3/0 | 2/3/3/0 | 0/4 | .02 trả 2→[103,102], 3→[104]. .03 có ba cha với danh sách rỗng |
| R59 | Include có lọc | 0/2/5/6 | 0/3/5/6 | 0/4 | .03 chỉ còn đơn 105 và 106 nhưng vẫn có năm khách. .04 còn sáu khách, không có đơn |
| R60 | Order → Customer → Region | 0/1/4/6 | 0/1/4/6 | 0/4 | 101 thiếu vùng, 102 có bit true, 104 có bit false. Ba nhãn Id |
| R61 | Count theo khách | 0/1/4/6 | 0/1/4/6 | 4/4 | .04 đếm [2,2,1,1,0,0]. Giữ đường cũ của R31 |
| R62 | FirstOrDefault theo khách | 0/1/4/6 | 0/1/4/6 | 0/4 | .04 trả [101,102,104,106,NULL,NULL]. Không tự đổi thành MIN trong compiler |

### Hàng, đối tượng và metadata

Trong [cases.json](cases.json), `O = [Id,CustomerId,PreviousOrderId]`, `C = [Id,RegionId]`, `R = [Id,Active]`. R55 là ba ô O rồi một C. R56–59 là hai ô C rồi danh sách O. R60 là ba ô O rồi một khách có thêm R hoặc NULL. R61–62 là hai ô scalar. Hàm `flatten` trong lab chuyển sang hàng phẳng để đối chiếu, giữ cả dòng con không có thực ở phía phải LEFT. Một danh sách rỗng không tạo ra đối tượng con với ID 0.

| Mã | Metadata của lệnh EF theo vị trí, `?` có thể NULL |
|---|---|
| R55 | Id int, CustomerId int, PreviousOrderId int?, Id int, RegionId int? |
| R56–59 | Id int, RegionId int?, Id int?, CustomerId int?, PreviousOrderId int? |
| R60 | Id int, CustomerId int, PreviousOrderId int?, Id int, RegionId int?, Id int?, Active bit? |
| R61 | Id int, OrderCount int? với giá trị thực luôn khác NULL |
| R62 | Id int, FirstOrderId int? |

**APP-98.** Trên một ứng viên, EF chạy `AsNoTracking().AsSingleQuery()` bằng LINQ thật, Dapper 2.1.66 dùng record phẳng cho R61–62, dùng multi-mapping cho R55–60 với `splitOn` và kiểu con có khóa ở vị trí đầu, Tedious 18.6.1 đọc ordinal. EF và Dapper cùng SqlClient, Tedious là driver TDS độc lập. TLS hai chặng, một lệnh và một tập kết quả mỗi ca. Dapper và Tedious có SQL riêng theo cùng ngữ nghĩa, ghi trước nhãn, projection và bind sau mở rộng. Với R60 kiểm hai điểm tách và quan hệ phải có thể vắng. Không sửa hoặc bỏ hàng ở client để khớp đáp án. Dapper và Tedious dựng thêm danh sách theo nhóm liên tiếp từ hàng đã kiểm. Đối chiếu cả hàng trước khi gom và kết quả sau khi gom. Dùng observer lab ở server để kiểm hàng EF trước khi ORM gộp.

Mỗi client phải giữ 220 lượt cũ, 451 hàng và 52 kết quả rỗng. Cộng 32 lượt mới, 106 hàng, 7 lần rỗng thành **252 lượt, 557 hàng và 59 lần rỗng**. Tổng **62 × 3 = 186 tổ hợp, 756 lượt**. Chỉ đạt một tổ hợp khi đúng mọi biến thể. Giữ 16 lượt CTE của Dapper và Tedious riêng như [G9.7](../g9.7/results.md). Không cộng lần thử lại, ca âm hay quy trình vào 756.

**GRAPH-98.** Với R56–59, 47 khách qua các ca, 42 đơn thật và 20 danh sách rỗng, tổng 62 hàng phẳng mỗi client. Kiểm lại đủ 24 ca R55–R60 bằng EF `AsTracking`, mỗi ca một DbContext mới để tránh dữ liệu trước làm sai Include có lọc. Kiểm cùng khóa cùng instance qua `ReferenceEquals`, thứ tự, liên kết ngược, quan hệ thiếu và số entity ở trạng thái Unchanged. R55.04 có 6 đơn và 4 khách. R60.04 có thêm 2 vùng. R59.04 chỉ có 6 khách. Không gọi SaveChanges, không lazy load. Một query mỗi ca. Kiểm tra tracker trống sau đường không tracking.

**META-98 và RPC-98.** A đối chiếu tên, kiểu, giá trị, thứ tự khai báo RPC với slot PG theo vị trí dùng. R58 dùng `@p` và `@p1`. R59 nhận đối số `n,floor` nhưng provider khai báo `@floor,@n`. R62 có thêm slot hằng TOP(1). Trường hợp dùng cùng tham số cho hai cận phải kiểm cả hai miền. Kiểm metadata khi rỗng, hai cờ NOCOUNT, DONE_COUNT theo số hàng phẳng khi bật cờ đếm, cờ RPC_NOMETADATA theo đường thực của driver. Không dùng map lấy tên cột làm khóa duy nhất.

## Kiểm ngoài ma trận

**SQL-98.** Sáu lệnh [T98](tsql.json) dưới dạng SQLBatch trên hai client Dapper/SqlClient và Tedious, 12 lần. Thêm RPC tham số hóa cho T98.01, .04, .06 trên cả hai, 6 lần. Tổng 18 lượt. Ghi loại gói thật từ observer. T98.01 tách hai slot int có cùng giá trị 2, T98.04 khai báo đảo thứ tự skip, take và ngưỡng, T98.06 giữ khoảng trắng cuối trong tên. Nếu API tự chọn RPC cho SQL hằng, dùng đường SQLBatch của driver và kiểm lại, không suy loại gói theo chuỗi.

| Mã | Điều cần chứng minh | Phản ví dụ bắt buộc, 50001 trước PG |
|---|---|---|
| T98.01 | Trang Order trước LEFT JOIN, alias K và PK ghép của OrderLines | Sắp xếp con chỉ bằng FK, thiếu LineNo |
| T98.02 | Đếm và lấy ngày giao cuối cùng trong hai phạm vi cùng alias. Đơn 102 có một bản ghi NULL, 103 không có bản ghi | Chuyển tương quan của TOP thành OR có nhánh độc lập |
| T98.03 | Tự nối qua PreviousOrderId, hai cột Id, hai occurrence | Dùng Id không xác định nguồn |
| T98.04 | Trang cha và con lọc đồng thời, tái dùng alias x trong hai khối độc lập | Bên ngoài đọc cột không được xuất của x |
| T98.05 | TOP(1) theo LineNo khi OrderId đã cố định, đơn 104 thiếu con | Chỉ ORDER BY Quantity, không đủ khóa. Thêm ca WITH TIES |
| T98.06 | Hai Id, tên nvarchar, bit có thể NULL sau LEFT | Đặt cùng alias tường minh cho hai cột xuất |

**FLOW-98.** Chạy lại [F01–F04](../g9.7/flows.json) và thêm [F05–F06](flows.json) trên mỗi client. Mỗi quy trình giữ một kết nối. F01–F04 giữ liên kết hàng/cột của G9.7 và 12 đối số độc lập ở các bước sau từ fixture. Riêng F05–F06, `path` là JSON Pointer từ danh sách gốc, `arg` đánh số từ 0. Sau bước đầu của F05 và F06, lấy mọi đối số từ **dữ liệu thực nhận**. F05 dùng số đếm 2 làm cỡ trang, chọn khách 2 và mốc đơn 102 để lọc rồi tìm đơn đầu của khách 1. F06 từ trang khách lấy đơn 104, xem vùng, tra lại đơn 101 và khách 1. Đạt **18 quy trình, 75 bước, 48 liên kết** gồm 51 + 24 bước và 27 + 21 liên kết. Nếu gặp lỗi, giữ các bước phụ thuộc ở trạng thái bị chặn và chạy tiếp quy trình độc lập.

| Nhóm | Phép kiểm bắt buộc |
|---|---|
| COMPOSE-98 · B/D | Khởi động riêng cùng binary với mapping đổi tên logic, vật lý, ID và dữ liệu. Biến đổi cả sáu câu T98, mỗi câu một ca dương và một phản ví dụ trong bảng trên qua Tedious. Ít nhất 12 lượt. Đổi vế FK, alias, chiều sắp xếp, thứ tự chiếu và giá trị thực. Đối chứng PG riêng. Không ghim kết quả cũ cho dữ liệu mới |
| REJ-98 · A/B | Ngoài phản ví dụ T98, thử alias trùng trong derived, tên mơ hồ trong ORDER BY, sai scope, FETCH thiếu ONLY hoặc sai khối, TOP và OFFSET cùng khối, TOP scalar khác 1, thiếu ORDER, trang thiếu khóa, đổi chiều cha, thiếu FK, cận NULL, âm, FETCH 0. Kiểm theo [tầng áp dụng](#giới-hạn-theo-tầng). Với lệnh hợp lệ trên dây bị compiler từ chối, 50001, số lần vào executor không đổi, câu hợp lệ kế tiếp qua cùng phiên. Lỗi khung TDS giữ hợp đồng đóng phiên hiện tại |
| PG-98 · C | Thử riêng bỏ chứng cứ, đổi origin, occurrence, role slot, hướng cạnh, bỏ khóa, bù NULL sai, tráo hai Id, thay nguồn ẩn. Kiểm cả trên trang rỗng. Thu quyền hoặc cấp quyền ghi, FK không validated, đổi PK, OID, attnum ẩn và typmod. Thiếu bằng chứng hoặc sai mapping không được trả dữ liệu. Sau khôi phục phải đọc đúng |
| CACHE-98 · B/C | Trên một phiên thử nóng, đổi cận, đổi dữ liệu con qua kết nối dựng fixture, lặp đọc, đổi câu rồi trở lại. Kiểm số lần prepare, giá trị mới, schema không cũ. Chạy lại T98.02 ASC và DESC theo Id. Bổ sung cả hai chiều theo DeliveredDay với Id phân xử hòa theo bảng dưới. Kiểm COUNT con 1.001 vẫn là một ô 1.001. Thử biên int32 bằng test chuyển kiểu có nhãn. Giữ lỗi scalar nhiều hàng [SCALAR-95](../g9.5/acceptance.md) |
| LIFE-98 · A/C | Một cha với 1.000 và 1.001 con. Trần dựa vào dòng TDS sau nối. Thử cả giới hạn 1 MiB bằng fixture chuỗi đủ rộng. Lỗi muộn 50002 phải bỏ toàn bộ kết quả, không DONE thành công, rollback và đóng phiên. Hủy khi chờ khóa con hoặc truyền giữa nhóm, timeout, reset TCP, shutdown. Chỉ một DONE_ATTN nếu đường ghi còn nguyên. Không còn khóa, phiên treo hoặc transaction rỗi |
| SNAP-98 · A/B/C | Kiểm khởi động và reload hợp lệ cùng format, từ chối mapping sai và reload chéo format. Kiểm epoch cũ và mới. Quay lui v7 bằng binary gốc và catalog cũ. Lặp 660 + 16 và kết quả S0 riêng của ba client trên 32 biến thể. Không có DDL triển khai |
| REG-98 · D | Cùng SHA sạch, fmt, clippy với cảnh báo là lỗi, Rust mặc định và đủ feature, kiểm PG gọi riêng, Python, hai profile tĩnh và [53 bước cũ](../g9.7/runbook.md). Giữ hồi quy R01–R54, CTE, FLOW-97, COMPOSE-97, REJ-97, kiểm lại COUNT. Hai image nguồn và ngoại tuyến × format 1–8, lần lượt 30, 84, 180, 324, 420+16, 516+16, 660+16, 756+16 |

### Giới hạn theo tầng

[ADR 0014](../decisions/0014-g98.md#xác-minh-giới-hạn-và-quay-lui) quy định cả giới hạn hình dạng và ngân sách dùng chung. Ghi tầng từ chối đầu tiên và nguyên nhân. Không yêu cầu một câu vượt rào ngoài để tới rào trong.

| Tầng | Biên kiểm và kết quả cần đạt |
|---|---|
| A/B · SQL mới | 3/4 lần xuất hiện bảng ở gốc với INNER/LEFT, 3/4 khối, 1/2 tầng con, 1/2 cạnh nhân hàng. Kiểm cận trang, 8/9 khóa và 32/33 cột khi đủ ngân sách. Ca ngoài phạm vi trả 50001, không vào PG |
| A/B · Parser và hồi quy | Giữ kiểm 6/7 nguồn trên đường quan hệ cũ. Kiểm 8.192/8.193 byte, 256/257 token, 32/33 tham số và slot kể cả hằng. Với giới hạn không thể cô lập qua TDS, thử trực tiếp tại đầu vào parser hoặc allocator Rust |
| B/C · Kiểu Rust | Thử trực tiếp 128/129 nút, độ sâu 16/17, 256/257 phụ thuộc, số nguồn và slot bằng cách sửa riêng một trường. Ở giới hạn, kiểm điều kiện kích thước độc lập. Cấu trúc sai vẫn bị chặn trước prepare, không panic |
| A/C · Thực thi | 1.000/1.001 dòng cuối, hai phía 1 MiB ROW và số đếm tràn. Kiểm lỗi muộn và dọn phiên theo LIFE-98 |
| B/C/D · Thứ tự NULL | Từ T98.02 giữ TOP(1), thêm `ORDER BY b.DeliveredDay ASC, b.Id` và `ORDER BY b.DeliveredDay DESC, b.Id`. Với đơn 101, [hai lô hàng](../g9.5/cases.json) cho kết quả lần lượt NULL và 5. PG phải dùng ASC NULLS FIRST, DESC NULLS LAST. Kiểm hai lần ngoài 18 lượt SQL-98 và 756 lượt chính |

## Hồ sơ bàn giao

D lưu `docs/evidence/g9/<sha>/g9.8/` với SHA đầy đủ, hash binary, fixture, catalog, phiên bản driver, dạng gói, trạng thái, số lệnh, metadata, kết quả từng ID, hàng phẳng, số gốc, liên kết và lỗi theo tầng. Chỉ dữ liệu tổng hợp. Trình kiểm ngoại tuyến phải phát hiện thiếu hoặc trùng ca, trộn SHA, đảo hàng, gộp mất cột, sai kiểu, mất con, gộp nhầm cha, sai liên kết, phát thêm truy vấn, thiếu ca từ chối hoặc ghi kết quả khi chưa chạy.

Đánh dấu từng nhóm đạt, sai, bị chặn hoặc chưa chạy. Chỉ kết luận đạt toàn mốc nếu mọi nhóm bắt buộc cùng đạt. Nếu LOAD-01 vượt ngưỡng, giữ lịch sử từng lần như [REG-97](../g9.7/results.md#hồi-quy), chưa niêm phong REG-98. Không nâng ngưỡng, thay mẫu số, thêm lịch BENCH hoặc chạy PERF-08. Kết quả chức năng được công bố riêng. Staging vẫn mở 0/11.
