# G9.10 · Bằng chứng và tiêu chí chức năng

[Giới hạn](../g9.10.md#giới-hạn-kế-hoạch-và-review) · [ADR 0016](../decisions/0016-g910.md) · [Kiểm TDS](tds.md) · [Hồi quy](regression.md)

## Tiền kiểm và S0

**Đã chạy ngày 02-01-2027 trên G9.9.** Mọi dữ liệu đều là mẫu lab của [bảy bảng](../../tests/clients/orm/fixture95.py). [Năm mã băm](inputs.sha256) khóa đầu vào và kết quả compiler. Không dùng SQL Server. Các lệnh ngoài EF qua TDS, quy trình trên phiên thật, Dapper và Tedious dành cho S0 trở đi.

| Thành phần | Quan sát đã tái lập |
|---|---|
| [LINQ](linq.cs) → [DbCommand](commands.jsonl) | EF Core SQL Server 10.0.6 với SqlClient 6.1.8. So trước khi gửi với 32 lệnh bắt ngoại tuyến, đúng 16 dạng SQL, 44 bind int và 20 NVARCHAR(4000). Lệnh dài nhất theo token có 86 token |
| [Probe Rust](preflight.rs) → [compiler v9](compiler-v9.jsonl) | MsSqlDialect phân tích được 42 SELECT. Compiler nhận R73, R74, R75.01, .02 và .04 cùng T910.03–04. Hai quy trình ghép được 5 liên kết trên fixture |
| [Đối chứng Rust](reference.rs) | PG 17.12, role đọc trên loopback tạm, trước bước TLS. Câu đối chứng riêng dùng array_position cho LINQ và unnest cho T-SQL. So đúng thứ tự, số ô và NULL của 32 + 10 đáp án, tổng 153 hàng |
| [EF qua gateway v9](lab.py) | Một kết nối, TLS hai chặng, pooling, tự kết nối lại và MARS đều tắt. 11 lần trả đúng, 21 lần 50001, kiểm `queries_started_total` sau từng lệnh, tổng tăng 11. Một reader được mã hóa trong phiên, về 0 sau đóng, readiness đạt |
| Biên EF ngoại tuyến | Độ dài 20/21/30/31/32/33 cho 20/30/30/40/40/40 tham số. Riêng thử `int?[] {101,null,101}` ở chế độ JSON gặp InvalidCastException trước interceptor. Đây là probe âm riêng, không thuộc 32 lần chạy |

### Tái lập

Từ gốc nhánh kế hoạch, dùng Bash, jq, sha256sum, Rust 1.95.0, .NET SDK 10.0.405, Python 3.12 và cache Cargo, NuGet theo tệp khóa. Hai lệnh lab dùng Docker cục bộ với image PostgreSQL 17.12 đã ghim và OpenSSL. Dòng đầu chạy ngoại tuyến, dòng kế tiếp thêm PG trực tiếp, dòng cuối thêm gateway TLS. Biến G99_BINARY trỏ tới tệp Release mặc định của [`4d7da84`](../g9.9/runbook.md#dựng-bản-ghép-sạch) có SHA-256 `f45ef395e39bf298ce6734097dfabd0514f09ed04da92cc090d618d0afbefc0f`.

```bash
export POSQL_LAB_PIN_PG=1 PYTHONDONTWRITEBYTECODE=1 DOTNET_CLI_TELEMETRY_OPTOUT=1
bash docs/g9.10/preflight.sh
bash docs/g9.10/preflight.sh --lab
bash docs/g9.10/preflight.sh --lab --binary "$G99_BINARY"
```

Nếu chưa có binary lưu riêng, dùng phần dựng Release của runbook trên checkout sạch tại `4d7da84d11bdc92ad60c90d0b28e104861a05a62` với cùng bộ công cụ. Khi sai hash, ghi nguyên nhân và kiểm lại build. Không thay hash để bỏ qua lỗi. Chỉ dùng [preflight.sh](preflight.sh) để xác nhận nền v9. Không sửa đáp án nền khi bổ sung v10.

### BASE-910 khi triển khai

D khóa từng lệnh, tên, kiểu khai báo, giá trị, phương thức gửi và kết quả mong đợi trước khi sửa compiler. Dùng EF Core LINQ thật, Dapper 2.1.66 qua SqlClient và Tedious 18.6.1 độc lập. Dapper và Tedious có lệnh riêng cho cùng nghiệp vụ. R75.03 gửi đủ 30 tham số rời, R76–80 dùng mảng trong một NVARCHAR(4000). Ghim dạng lệnh sau khi driver xử lý. Không tự đổi chiến lược khi lỗi, lọc tại client, chia lượt hoặc chạy lại bằng câu khác.

Đo lần lượt trên Release G9.9 v9, ứng viên v9 và ứng viên v10. Với mỗi bộ, lưu khóa (client, ID, biến thể), lớp thành công hoặc từ chối, số lần vào executor, metadata, hàng theo thứ tự và lỗi chính xác. Công bố riêng các ca giữ được, mới qua, vẫn trượt, hoặc mất so với nền. Chỉ khẳng định tăng 63 lượt nếu **từng client** đều từ 11 lên 32 trên cùng lệnh và dữ liệu. Ghi riêng khác biệt của driver nếu tìm thấy ở S0. Khởi động song song [hai ca REG-99](regression.md) trên lịch lab riêng.

## Lệnh và đáp án

[Đầu vào và hàng mong đợi](cases.json) gồm bốn biến thể cho mỗi ID. Các cột đều int, dấu ? biểu thị nullable. Luôn kiểm metadata cả tập rỗng. Giữ số lần lặp của hàng và thứ tự theo khóa, không sắp lại sau khi nhận.

| ID | Câu hỏi của ứng dụng và đường truyền | Cột theo ordinal | Số hàng .01–04 |
|---|---|---|---|
| R73 | Khách thuộc vùng đã chọn, Contains mặc định, kể cả rỗng và NULL | Id, RegionId? | 0,4,7,3 |
| R74 | Khách ngoài vùng, phủ định Contains với phần bù NULL của EF | Id, RegionId? | 7,3,4,6 |
| R75 | Loại khóa khách, gồm int32 min/max và 7–27 có chín giá trị 27 đệm thêm | Id, RegionId? | 7,7,6,9 |
| R76 | Chọn đơn theo khóa, JSON gồm rỗng, lặp, âm và 1–256 | Id, CustomerId | 0,3,2,6 |
| R77 | Đơn ngoài tập khách, NOT IN mảng rỗng giữ cả sáu đơn | Id, CustomerId | 6,2,3,0 |
| R78 | Chọn theo đơn trước, nguồn nullable, mảng không chứa NULL | Id, PreviousOrderId? | 0,1,2,1 |
| R79 | Phủ định trên cùng cột, giữ OR IS NULL do EF phát | Id, PreviousOrderId? | 6,4,4,6 |
| R80 | OrderLines INNER JOIN Orders, lọc khách qua mảng và sắp theo PK ghép của dòng | OrderId, LineNo, CustomerId | 0,4,6,7 |

R73–75 dùng mặc định. R76–80 dùng `UseParameterizedCollectionMode(ParameterTranslationMode.Parameter)` thiết lập từ đầu. R78.03 dùng [101,101]. Với phần tử NULL, dùng R73–74 kiểm bù NULL từ LINQ và T910.05–08 kiểm trực tiếp payload JSON trên dây. Không ghi ca lỗi provider thành lỗi gateway hoặc ca đạt.

### SQL-910

[Dãy T910](tsql.json) chạy nguyên văn qua Dapper và Tedious. Mỗi client gửi T910.01–04 bằng SQLBatch thực và .05–10 bằng RPC sp_executesql. Nếu cần gọi trực tiếp SqlClient cho SQLBatch, ghi đúng transport và API theo kết quả bắt trên dây. So giao thức với [hợp đồng A](tds.md).

| Mã | Ý nghĩa cần phân biệt | Số hàng mỗi câu |
|---|---|---|
| .01–02 | IN 32 hằng, NOT IN 17 hằng | 9,3 |
| .03–04 | RegionId NOT IN (10,NULL) và IN (20,NULL) | 0,2 |
| .05–08 | PreviousOrderId với [101,null], lần lượt NOT IN, IN, EXISTS bù NULL và NOT EXISTS bù NULL | 0,2,4,2 |
| .09 | [2,7,2] không nhân lặp do mảng. LEFT JOIN giữ hai đơn khách 2 và một hàng (7,NULL) | 3 |
| .10 | Hai mảng khách và đơn loại trừ, kết quả đúng 101 và 103 | 2 |

### FLOW-910

[Hai quy trình](flows.json) trên mỗi client, mỗi quy trình giữ một kết nối. Các bước đọc thật, không lấy tham số kế từ đáp án tĩnh. So cột nguồn theo ordinal bắt đầu từ 0, danh sách trích ra, tham số sau khi provider biến đổi và hàng đầu ra. Ví dụ F09 trên bản sao fixture, chuyển khách 4 khỏi vùng 10. Danh sách đơn phải mất 106 ngay từ bước thứ hai. Nạp lại dữ liệu ban đầu trước khi tính điểm.

- F09 lấy R73.02 → R80.02 → R76.02 → R78.02. Danh sách khách [2,4,5,8] cho dãy đơn [102,103,103,106]. Chỉ ở cạnh này loại trùng theo thứ tự gặp đầu tiên. Hai lần sau gửi [102,103,106], hàng cuối (104,102).
- F10 lấy cột thứ hai của R77.02 → R75.02 → R80.03. Loại khách [3,4], dùng [1,2,5,6,7,8,9] để tìm đủ sáu dòng. Không thay ordinal 1 bằng 0.

## Cách tính kết quả

| Nhóm | Một client | Ba client |
|---|---|---|
| [APP-99 giữ lại](../g9.9/results.md#ứng-dụng) | 292 lượt, 672 hàng, 69 rỗng | 876 lượt |
| R73–80 | 32 lượt, 126 hàng, 5 rỗng | 96 lượt, trong đó có đối chứng |
| APP-910 | 80 mã, 324 lượt, 798 hàng, 74 rỗng | **240 cặp mã/client, 972 lượt, 2.394 hàng, 222 kết quả rỗng** |
| FLOW-910 tính riêng | 10 quy trình, 40 bước, 27 liên kết | 30 quy trình, 120 bước, 81 liên kết |

SQL-910 tính riêng 10 lệnh × 2 client = 20 lượt, 54 hàng. Giữ riêng 16 CTE, 24 lượt tracking EF, 18 lượt T98, 4 lượt kiểm thứ tự NULL, 24 lượt T99, các đối chứng scalar, paging, mapping và đối tượng cũ. Không tính probe âm, lần đo lặp, ca rollback, image hoặc dữ liệu chẩn đoán vào APP-910.

## Kiểm chứng bổ sung

| Nhóm | Tiêu chí trên ứng viên |
|---|---|
| RPC-910, META-910 | A kiểm [biên dây](tds.md) trên hai binary, đủ các cột cho từng ID, NULL và thứ tự, kể cả T910.09. Phân biệt 32/33 RPC, 32/33 slot, padding tới 40 bind, đối số khác thứ tự, lặp tên và lặp giá trị |
| REJ-910 | B thử 16/17, 20/21, 30/31/32/33 phần tử rời, 0/1/255/256/257 phần tử JSON, SQL NULL, JSON null, dấu âm, số mũ, thập phân, chuỗi, object và sai cú pháp. Bác sai đường dẫn, sai WITH, projection thừa, thay một vế bù NULL, alias mơ hồ, ba mảng, trộn vai trò và tràn ngân sách tổng. Mỗi RPC hợp khung ngoài miền trả 50001, không vào executor, lệnh chuẩn kế tiếp đúng trên cùng phiên |
| COMPOSE-910 | B/C đổi alias, tên vật lý và thứ tự khai báo, thêm bảng ngoài bộ bảy bằng cấu hình. Chạy lại 32 lệnh cùng T910 trên mapping thay thế, so đủ 42 đáp án. Thử cột ẩn chỉ lọc, khóa ghép và quan hệ thiếu FK. Không đặc cách tên khách, đơn hay ID của fixture |
| PG-910 | C sửa từng phần của plan hợp lệ trong test Rust. Bác mất cờ, sai slot hoặc vai trò, alias, kiểu, thứ tự, nullable, nguồn và cây quá cỡ trước BEGIN. Dưới khóa thử thu hồi quyền, đổi kiểu, FK hoặc thay bảng cùng tên kể cả khi không có hàng. Giữ lỗi nội bộ khác với từ chối đầu vào |
| CACHE-910 | Dùng lệnh RPC T910.06 cho [], [101], [null], [101,null] và 256 phần tử liên tiếp. Đầu tiên miss, sau đó hit khi khóa không đổi. Kết quả phải đổi theo bind. Thử tráo hai mảng, thay tên cột kết quả, đổi epoch, thay loại tham số, lỗi và hủy. Không giữ bind, không bỏ kiểm quyền |
| LIFE-910, SNAP-910 | Kiểm ATTENTION khi chờ khóa và khi truyền bằng ACK thực, ngắt kết nối không ACK, timeout, 1.000/1.001 hàng, 1 MiB ±1 byte và đúng ngưỡng. Lỗi muộn 50002 thì bỏ kết quả và phiên. Không còn khóa, phiên hoặc giao dịch treo sau 5 giây. Reload 10→10 giữ phiên cũ, phiên mới thấy snapshot mới. Bác đổi 9↔10 tại chỗ |
| ROLLBACK-910 | Drain và chạy lại bản v9 ghim cùng catalog v9. Giữ 876 lượt, 16 CTE và kết quả BASE-910 của từng client, kiểm cả 11 ca EF đúng và 21 lần từ chối. Không sửa DB khi quay lui |
| REG-910 | Chạy [53 bước, quick và LOAD-01](regression.md) theo lịch gốc. Hai bước còn mở nằm trong 53. Ghi mọi lần trượt. Không dùng CI thay mặc định hoặc thay G7 bằng ứng viên |

## Nghiệm thu S6

- Từ một SHA sạch, D mở rộng [runbook G9.9](../g9.9/runbook.md) và bộ kiểm ngoại tuyến cho G9.10. Chạy fmt, Clippy với cảnh báo là lỗi, workspace Rust mặc định và đủ feature, mọi target, doc test, test Python, các bộ chức năng G4–G9.9 và S0–S5 trên ứng viên. Giữ profile tĩnh, kiểm catalog không biết bằng version thực sự chưa hỗ trợ. Chạy riêng Release mặc định và bản quan sát, không bật tính năng lab trong image phát hành.
- Hai image xây từ nguồn và đóng gói ngoại tuyến đều chạy format 1–10. Số lượt mỗi format lần lượt 30, 84, 180, 324, 420, 516, 660, 756, 876, 972. Từ format 5 thêm 16 CTE cho từng format. Kiểm profile tĩnh, readiness, dọn phiên và rollback.
- Lưu dưới `docs/evidence/g9/<sha>/g9.10/` manifest, toolchain, SHA từng nhánh, binary và fixture, ma trận từng client, các nhóm riêng, lịch sử và giới hạn. Chỉ lưu dữ liệu tổng hợp và log đã lọc. Bộ kiểm phải bác thay giá trị, mất NULL, thiếu hoặc lặp ID dù đủ tổng, đổi thứ tự, tráo payload, dùng đáp án tĩnh cho FLOW, nhầm lỗi provider và thiếu lượt trượt. Tách kiểm tính trung thực của hồ sơ khỏi kết luận đạt toàn mốc.
- D ghi riêng khả năng đã qua, giới hạn và vấn đề còn mở trong results, status và bàn giao A–D. Không đánh dấu đạt toàn mốc khi còn thiếu nhóm. Hoãn PERF-08 và 207 đường. Staging mở 0/11.
