# G9.9 · Đối chiếu từ LINQ, T-SQL đến PostgreSQL và kết quả client

[Giới hạn kế hoạch và review](../g9.9.md#giới-hạn-kế-hoạch-và-review) · [Kiểu và phép toán](../decisions/0015-g99.md) · [TDS](tds.md) · [PostgreSQL](postgres.md) · [Đầu vào đã ghim](inputs.sha256)

D99.1–5 giữ đáp án và mẫu số. Mục tiền kiểm ghi số liệu của kế hoạch. Các mục dưới đây quy định cách chấm v9. Xem [kết quả trên bản ghép](../status.md#bàn-giao-g99) và [quyết định sau review](../decisions/0015-g99.md).

## Tiền kiểm trên G9.8

Ngày 01-01-2027. Nền `278d42c` cùng mã nguồn Rust, tests và tệp khóa Cargo với ứng viên G9.8 [`71f3c4b`](../evidence/g9/71f3c4b/g9.8/manifest.json). Dùng [catalog v8](../../crates/posql-catalog/src/lab-v8.toml) và [bảy bảng tổng hợp](../../tests/clients/orm/fixture95.py).

| Tầng | Kết quả đã kiểm |
|---|---|
| [LINQ](linq.cs) | EF Core SQL Server 10.0.6 và Microsoft.Data.SqlClient 6.1.8. Cùng DLL thu và chạy [40 DbCommand](commands.jsonl) ở ReaderExecutingAsync. 10 dạng SQL, mỗi lệnh một `@n int`. So toàn bộ lệnh và tham số trước khi driver đóng gói |
| [Rust](preflight.rs) | Cả 48 câu đều phân tích được thành một truy vấn với MsSqlDialect, giới hạn đệ quy 16. [Compiler format 8](compiler-v8.jsonl) nhận 4/40 lệnh EF, chỉ R63. 36 lần `Unsupported SELECT feature`. Đỉnh 66 token có nghĩa. T99 nhận 0/8. Hai quy trình có 8 bước, 6 liên kết hợp lệ trên fixture |
| [Đối chứng Rust trên PostgreSQL 17.12](reference.rs) | 40 đáp án ORM gồm 115 hàng và 10 kết quả rỗng. 8 đáp án T99 gồm 28 hàng. So từng ô theo thứ tự, giá trị số dạng chuỗi giữ scale. Thử riêng bình phương rộng và so sánh tổng `19999999999.98` với `19.98` bằng phép ghép chỉ đọc. Với SELECT rỗng 12 cột, kiểm kiểu, typmod và sự hiện diện của OID/attnum. Tổng và tích không ép kiểu có typmod −1. Ép kiểu cuối giữ đúng p/s kể cả COALESCE |
| [Gateway v8 thật](lab.py) | TLS hai chặng. EF mở một kết nối, tắt pooling và MARS. R63.01–04 đúng, R64–72 trả 50001 cả 36 lượt. Đo `queries_started_total` sau từng lệnh, tổng chỉ tăng 4. Đóng phiên còn 0 reader và readiness đạt |

Đối chứng trực tiếp dùng `posql_reader` chỉ đọc qua loopback trên PG tạm, trước khi bật TLS cho gateway. Lệnh PG viết riêng, không nhận SQL từ compiler hoặc từ client. Các quy tắc kiểu SQL Server là hợp đồng cần kiểm tiếp. Chưa chạy SQL Server, Dapper, Tedious, T99 qua TDS, F07–08 liên hoàn hoặc format 9 trong tiền kiểm.

### Tái lập

Từ checkout kế hoạch, dùng Bash, jq, sha256sum, Rust 1.95.0, Python 3.12, .NET SDK 10.0.405 và cache Cargo/NuGet theo tệp khóa. Lab cần OpenSSL, Docker cục bộ và image `postgres:17-bookworm` 17.12 đã ghim. Lệnh cuối dùng bản Release G9.8 được lưu riêng, kiểm SHA-256 trước khi chạy.

```bash
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1 DOTNET_CLI_TELEMETRY_OPTOUT=1
bash docs/g9.9/preflight.sh
bash docs/g9.9/preflight.sh --lab
bash docs/g9.9/preflight.sh --lab --binary "$G98_BINARY"
```

Nếu phải dựng lại bản đối chứng, dùng lệnh sau ở gốc repo rồi chạy dòng cuối trên. Dùng môi trường và toolchain của [G9.8](../g9.8/runbook.md#dựng-và-chạy-trên-một-sha). Nếu mã băm khác, ghi sai khác và kiểm nguyên nhân trước khi dùng. Không thay mã băm kỳ vọng để bỏ qua sai khác.

```bash
w=$(mktemp -d)
git worktree add --detach "$w/G98" 71f3c4b2e387d9e91f55560f520c0401fce39e33
(
  cd "$w/G98" || exit 1
  export CARGO_TARGET_DIR="$PWD/target"
  cargo build --locked --offline --release --bin posql-server \
    --example pg_load --example sales_load --example compiler_sql --example response_bench
)
G98_BINARY=$w/G98/target/release/posql-server
echo "460cb83df335bbb39c51b73d06e36b4d95ffb371593fe6c37e7ec1a239b95db2  $G98_BINARY" | sha256sum -c -
```

## Cách tính kết quả

D99.1 ghi BASE-99 bằng EF Core LINQ thật, Dapper 2.1.66 trên SqlClient và Tedious 18.6.1 độc lập. Dapper và Tedious có tập lệnh cố định của riêng mình theo cùng nghiệp vụ. Kiểm driver không đổi đường lệnh sau khi gặp lỗi, không chạy biểu thức lọc hoặc tính tiền ở client. Dùng một lệnh, một tập kết quả trên mỗi ca. Duy trì TLS hai chặng, không dùng pooling hay MARS. Mỗi bước ghi client, ID, biến thể, mã lệnh, trạng thái, số hàng, metadata và so sánh giá trị.

| Nhóm | Mỗi client | Toàn bộ |
|---|---:|---:|
| R01–62 trên v9 giữ đủ [G9.8](../g9.8/results.md) | 252 lượt, 557 hàng, 59 rỗng | 756 lượt |
| R63–72, mỗi mã bốn biến thể | 40 lượt, 115 hàng, 10 rỗng | 120 lượt |
| APP-99 | 72 mã, 292 lượt, 672 hàng, 69 rỗng | 216 cặp mã/client, **876 lượt, 2.016 hàng, 207 kết quả rỗng** |
| CTE giữ riêng | Dapper và Tedious mỗi client 8 | 16 lượt |
| FLOW-99 giữ riêng | 8 quy trình, 33 bước, 22 liên kết | 24 quy trình, 99 bước, 66 liên kết |
| SQL-99 giữ riêng | Dapper và Tedious mỗi client 8 SQLBatch và 4 RPC | 24 lượt |

Không cộng CTE, luồng liên hoàn, tracking, lỗi, chạy lại, quan sát có feature hoặc image vào APP-99. Đếm tiến bộ bằng hiệu tập ID **cùng client, cùng biến thể** so với v8 gốc. R63 bắt buộc giữ. S0 đo được 4/40 trên cả ba client. R64–72 mở thêm 36 lượt mỗi client, tức 108 lượt. Nếu client chưa gửi được lệnh, ghi riêng lỗi client và giữ nguyên mẫu số.

## Giá trị và metadata

D99.2–3 dùng [đáp án](cases.json) và [lệnh EF thật](commands.jsonl). Cột khóa là int bắt buộc trừ PaymentId sau LEFT JOIN. Dấu `?` chỉ cột cho phép NULL theo hợp đồng gateway. `d` là decimal(12,2). Thứ tự hiển thị là thứ tự cột trên dây. So cả tiêu đề kết quả rỗng.

| Mã | Bốn giá trị n | Cột theo vị trí | Số hàng theo biến thể |
|---|---|---|---|
| R63 | 0,1,4,6 | Id, Price d | 0,1,4,6 |
| R64 | 0,1,4,6 | Id, Y int?, M int?, D int? | 0,1,4,6 |
| R65 | 2023,1,2024,2025 | Id, DayValue date | 0,1,1,2 |
| R66 | 0,3,4,6 | Id, Days int? | 0,3,4,6 |
| R67 | 0,3,5,6 | Id, Twice decimal(13,2) | 0,3,5,6 |
| R68 | 0,2,3,6 | Id, Squared decimal(25,4) | 0,2,3,5 |
| R69 | 100,101,103,106 | OrderId, LineNo, Total decimal(25,4) | 0,2,5,7 |
| R70 | 100,102,103,108 | Id, Net d | 0,2,3,8 |
| R71 | 100,101,102,106 | Id, PaymentId int?, Net d | 0,2,3,9 |
| R72 | 100,101,103,106 | OrderId, LineNo, Difference decimal(13,2) | 0,2,4,5 |

- Lấy dữ liệu từ bảng gốc và đối chiếu độc lập với PG. So thứ tự, bội số, NULL, nhãn và ordinal trước khi chuyển thành đối tượng .NET hoặc JS. Không sắp lại hàng, làm tròn hoặc loại dòng sau khi đọc. R65 phải cho ngày với phần giờ 0 ở .NET. Kiểm ngày UTC và UTC+7, kể cả năm 1, không dùng constructor JS tự cộng 1900 cho năm nhỏ.
- R67 phải trả `19999999999.98`. R68 có điều kiện `Id <> 5` trong SQL để giữ miền kiểm bằng JS. Thử riêng sản phẩm 5 với kết quả `99999999999800000000.0001`, kiểm hệ số nguyên ở Rust, PG, byte TDS và decimal .NET. Không dùng Number của Tedious làm chuẩn số rộng. Ghi giới hạn nếu driver làm mất chữ số.
- R69.03 có dòng âm `-10.5000`. R71.04 giữ thanh toán 103 có Amount NULL và đơn 103 thiếu thanh toán, phân biệt bằng PaymentId. Ở [R72](commands.jsonl), SELECT tính `LineTotal - Price` từ hai cột d cho (13,2). WHERE so `Price + Price <= LineTotal` ở cùng scale, không ép tổng về d. Kiểm cả trường hợp bằng. Biểu thức `(d + d) - d` nằm ngoài hợp đồng. Trong ca độc lập, đổi ProductId của dòng (101,2) thành 5. R72.02 chỉ còn (101,1). T99.06 có thêm (101,2) mang 19.98 vì tổng `19999999999.98` lớn hơn LineTotal. Khôi phục dữ liệu. Ca này phát hiện ép tổng ngược về d.
- Mỗi lệnh so đặc tả RPC và số slot cả hằng. Lặp giá trị qua hai tên biến, cùng tên ở hai lá, đảo thứ tự khai báo và thêm NULL có kiểu. Kiểm thay đổi vị trí nhưng giữ nguyên giá trị vẫn bị phát hiện. Thử DATEDIFF với hai bind ngày khác tên, kiểm cả dấu và thứ tự slot theo cây trước khi đảo phép trừ. So COLMETADATA và dữ liệu bằng cả Rust và kết quả client.

## Ngoài ma trận

D99.4 ghi từng nhóm riêng. [T99.01–08](tsql.json) chạy nguyên văn bằng SQLBatch ở hai client. Với các biến thể RPC, thay đúng hằng của điều kiện `<=` ở .01, .03, .04 và .08 bằng `@n int` lần lượt 4,104,103,104. Giữ nguyên đáp án và xác minh loại thông điệp thực. Mỗi client có 28 hàng SQLBatch và 20 hàng RPC.

| Nhóm | Điều kiện đạt và cách phát hiện sai |
|---|---|
| SQL-99 | .01 hiệu âm, .02 ngày 29, .07 hiệu một ngày trong WHERE. .03 cộng với NULL, .04 int × d cho (23,2), .05 ID thay NULL, .06 hai nguồn qua JOIN, .08 lồng hai COALESCE có hai slot hằng riêng |
| COMPOSE-99 | Đổi tên logic, tên vật lý, ID, alias và thứ tự hai vế FK trong catalog lab thứ hai. Chạy lại cả tám dạng, thay giá, ngày, dòng thiếu và khóa. Dùng đáp án riêng từ fixture đã đổi và PG. Thử thêm d × int đảo vế, hai nguồn đều NULL, IS NULL trên tổng nullable và phép tính ở cả hai vị trí. Cấm dựa vào chuỗi SQL mẫu hoặc ID cố định |
| REJ-99 | Mỗi họ có ca âm. Ngày với đơn vị biến, style hoặc kiểu sai, hàm không cho phép, ép hẹp, so sánh sai scale, chia, literal sai miền, precision sai, tên mơ hồ, thiếu ORDER BY hoặc một phần PK, ON ngoài FK, trộn khối hoặc cột bị cấm. Lệnh hợp lệ ở tầng TDS nhưng ngoài hợp đồng phải trả 50001, bộ đếm bắt đầu thực thi không tăng, lệnh tốt kế tiếp chạy cùng phiên |
| BUDGET-99 | Kiểm đúng trần và vượt một đơn vị ở tầng có thể chạm tới. 8.192 byte, 256 token, 32 tham số RPC, 32 slot gồm hằng, 32 cột, 8 khóa sắp xếp, 16 mức sâu, 128 nút, 256 phụ thuộc. Tách kiểm khung RPC 128 KiB, giới hạn AST, cây nội bộ và ca đầu cuối. Không nhận là đã kiểm qua dây khi tầng trước chặn sớm |
| FLOW-99 | Giữ F01–06. [F07](flows.json) dùng Id 4, năm 2024 và Id 3. F08 dùng OrderId 103, OrderId 101 và PaymentId 102. Mỗi ca giữ một kết nối, lấy tham số sau bước đầu bằng JSON Pointer từ **kết quả thực vừa kiểm**. Thiếu dòng, sai khóa, NULL hoặc giá trị gán sẵn đều làm hỏng phép kiểm. Thay một đầu ra để thử bộ kiểm |
| REG-ORM | Giữ riêng 24 lượt tracking EF, 18 lượt T98 và 4 lượt thứ tự NULL, kiểm hai scalar trên dây khi đổi dữ liệu. Giữ các đối chứng trang, mapping, multi-mapping và đối tượng của mốc trước. Bác lặp hoặc thiếu ID khi tổng số vẫn đủ |
| PG/CACHE/LIFE/SNAP | Áp dụng [hợp đồng A](tds.md) và [hợp đồng C](postgres.md) cho nhánh mới cùng các đối chứng cũ. Kiểm sửa chứng cứ và quyền, kể cả 0 hàng và cache nóng, kiểm rollback có chốt, ACK khi hủy, 1.000/1.001 hàng, 1 MiB ±1 byte và đúng ngưỡng. Khi lỗi muộn 50002 bỏ cả kết quả và kết nối. Kiểm reload, drain và quay lui v8 |

## LOAD-01

[G9.8](../g9.8/results.md#load-01) có 6/27 lượt mặc định vượt 10 ms qua ba lần, cấu hình CI có 0/9. Số này chưa chỉ ra nguyên nhân. Không dùng bài đo này thay việc kiểm chức năng hoặc trì hoãn S1–S5.

1. D giữ riêng một phiên đo ngắn ở S0 cho bản gốc và một lần chấm mỗi cấu hình ở S6. Chạy tuần tự khi không build, không chạy image/test khác. Ghi CPU quota, tải máy, RAM, dung lượng, PG, SHA, binary và thứ tự chạy. So cùng đường trực tiếp và gateway, giữ nguyên dữ liệu, profile, kết nối và cỡ mẫu của bộ cũ.
2. Mặc định làm nóng 1 giây, đo 4 giây. CI làm nóng 3 giây, đo 8 giây. Mỗi cấu hình gồm ba lượt cho từng mức 1/5/10 client. **Từng lượt** yêu cầu chênh p95 truy vấn nhỏ tối đa 10 ms, đúng dữ liệu và dọn hết phiên. Giữ mọi điều kiện khác trong bộ kiểm. Không gộp trung bình, lấy lần tốt nhất hoặc thay default bằng CI.
3. Nếu trượt, giữ báo cáo gốc. A đo nhận lệnh, ghi và flush. B kiểm đường compiler thực sự đi qua. C đo chờ khóa, catalog, prepare, đọc và kết thúc. D đối chiếu v8 với ứng viên trong cùng điều kiện. Chỉ một lượt chẩn đoán riêng có gắn đo thời gian, không tính điểm. Đặc biệt kiểm profile tĩnh của LOAD-01 trước khi quy lỗi cho v9.
4. Chỉ chạy lại cùng SHA khi có lỗi hạ tầng xác định làm hỏng phép đo, ghi nguyên nhân, tối đa một lần. Vượt ngưỡng là kết quả hợp lệ. Nếu phát hiện nguyên nhân trong mã, sửa trên nhánh sở hữu với test tái hiện rồi chốt ứng viên mới. Nếu chưa xác định được, giữ mở và ghi người theo dõi. Không chạy PERF-08, `screen` hoặc 207 đường.

## Hồi quy và điều kiện chốt

D99.5 dùng checkout sạch và một SHA ứng viên chứa đủ A/B/C/D. Bắt đầu bằng [53 bước đã có](../evidence/g9/71f3c4b/regression/checks.json), giữ tên và tiêu chí, chạy thêm các nhóm của G9.9. Ghi từng nhóm riêng.

- Rust fmt, Clippy `-D warnings`, test mọi target và doctest ở cấu hình mặc định và đủ feature. Liệt kê test ignored, chạy từng ca cần fixture theo đúng điều kiện. Kiểm Python, workflow cũ và job mới. Báo trạng thái GitHub riêng với kết quả chạy tại lab.
- Chạy các bộ chức năng G4–G9.8 trong [runbook nền](../g9.8/runbook.md), gồm MAP-96 dùng format lạ thực sự, kiểm legacy và `catalog-v1`. Không bỏ bước cũ chỉ vì đã qua ở SHA khác. Đối chiếu APP-99 cùng tất cả nhóm độc lập trên Release mặc định. Kiểm gói và chốt nội bộ bằng binary lab cùng nguồn với hash riêng.
- Hai image dựng từ nguồn và đóng gói ngoại tuyến, mỗi image chạy format 1–9 lần lượt 30, 84, 180, 324, 420, 516, 660, 756 và 876 lượt. Mỗi format từ 5 thêm 16 CTE. Giữ hai profile tĩnh và kiểm rollback thật. Không cộng lượt image vào mẫu số chính.
- Lưu ở `docs/evidence/g9/<sha>/g9.9/`. Manifest có SHA, SHA từng luồng, toolchain, driver, lệnh, hash đầu vào và binary, mã ca, trạng thái, log đã lọc, số phiên cuối và lần thử lỗi. Tách thư mục phát triển S0–S5. Tránh bí mật và dữ liệu thật. Bộ kiểm ngoại tuyến phải phát hiện đổi SHA, lệch hash, sai vị trí, mất hoặc trùng ca, thiếu xác nhận hủy, thay kết quả default bằng CI. Chạy lại sau khi dọn tệp tạm.
- Chỉ báo đạt toàn mốc khi 53/53 bước nền cùng mọi nhóm G9.9 bắt buộc đều đạt trên ứng viên đó. Nếu còn lỗi, ghi nhóm đạt, nhóm thiếu, người phụ trách và điều kiện kiểm lại. Cập nhật kết quả, sổ nhánh và bàn giao A–D cùng lúc. Staging vẫn mở 0/11.
