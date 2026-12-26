# G9.4 · Kết quả tích hợp Rust

[Phạm vi và loại trừ](../g9.4.md#giới-hạn-kế-hoạch-và-review) · [Bàn giao A–D](../status.md#bàn-giao-g94) · [Chạy lại](runbook.md) · [Manifest](../evidence/g9/4183949/g9.4/manifest.json)

**Chức năng đã đạt trong lab. BENCH-94 còn mở.** Bản ghép `41839491882fa903442489f7edc61fd6038b3392` đạt 78/78 tổ hợp và 324/324 biến thể qua TDS. S6 đã chạy hết ba lịch hiệu năng. Một cảnh báo và các phép so chưa đủ căn cứ được giữ nguyên. Chưa dùng ứng dụng nghiệp vụ thật hoặc SQL Server đối chứng. Không dùng tỷ lệ đạt trong lab làm tỷ lệ tương thích MSSQL.

## Phạm vi chạy được

Chọn `catalog-v1` và [TOML format 4](../../crates/posql-catalog/src/lab-v4.toml). Trên sáu bảng đã khai báo, ứng dụng có thể đọc hóa đơn, nối nhiều nguồn theo FK, giữ cả bản ghi không khớp, tự nối Orders, nhóm và lọc bằng HAVING, tổng hợp, DISTINCT và so hai tập khóa. [Compiler](../../crates/posql-compiler/src/catalog/resolve/relational.rs) phân giải tên, kiểu, NULL và slot. [PostgreSQL](../../crates/posql-postgres/src/catalog.rs) thực hiện phép toán trong giao dịch chỉ đọc. TDS trả một bộ kết quả cho mỗi lệnh. Không nhúng ORM vào gateway.

Mỗi SELECT có tối đa sáu nguồn và năm JOIN trong phạm vi được duyệt. Phép tập hợp nhận đúng hai SELECT phẳng, một bảng mỗi nhánh. Trần phản hồi vẫn là 1.000 hàng và 1 MiB ROW. Chưa hỗ trợ T-SQL tùy ý, subquery, CTE, migration, ghi, transaction do client điều khiển, stored procedure hay MARS. Một kết nối TDS còn gắn với một kết nối PG. Xem [hợp đồng v0.11](../contracts.md#v011--chg-011).

## Nghiệm thu trên cùng ứng viên

| Bộ kiểm | Kết quả | Bằng chứng |
|---|---|---|
| Format 4 | EF Core LINQ, Dapper, Tedious mỗi client 108 ca, 223 hàng và 26 kết quả rỗng. Tổng 669 hàng và 78 bộ rỗng | [Ma trận](../evidence/g9/4183949/g9.4/matrix.json) |
| JOIN, nhóm, tập hợp | R15–R26 gồm 12 nghiệp vụ mới × 4 bộ bind × 3 client. Đúng hàng, bội số, NULL, nhãn và thứ tự theo ca | [JOIN](../evidence/g9/4183949/g9.4/joins.json) · [Tổng hợp](../evidence/g9/4183949/g9.4/aggregates.json) · [Tập hợp](../evidence/g9/4183949/g9.4/sets.json) |
| Thay tên vật lý | 324/324 sau đổi tên bảng hoặc cột có khoảng trắng và dấu chấm, giữ cùng binary | [Remap](../evidence/g9/4183949/g9.4/renamed94.json) |
| BASE-94 | G9.3 và G9.4 trên format 3 đều đọc đúng 180 ca. Cả hai từ chối 144 ca mới bằng 50001 trước PG. R22 dùng bảng đã có nhưng cần DISTINCT, 11 mã còn lại cần bảng mới | [G9.3](../evidence/g9/4183949/g9.4/base94.json) · [G9.4](../evidence/g9/4183949/g9.4/legacy94.json) |
| META-94 | 144/144 RPC mới có một INTN `0x26`, tối đa 4 byte. Thêm ba lượt riêng kiểm cả hai biên bigint. Binary `catalog-lab` tách khỏi Release | [Kiểu bind](../evidence/g9/4183949/g9.4/rpc94.json) |
| Phạm vi và biên | 14 lệnh đúng, 16 lệnh bị chặn trước PG, 5 ca dữ liệu biên, 2 lỗi tràn 50002. RIGHT giữ 8 hàng, FULL 11, ON 7, WHERE 2. Thử nhóm và tập hợp trên 40.000 hàng | [Guards](../evidence/g9/4183949/g9.4/guards.json) |
| PG-94 và CACHE-94 | Thay OID, quyền, khóa và CHECK, hai phiên đảo thứ tự bảng, bảng con, nhánh rỗng, đổi cột và epoch. AVG kiểm đúng nửa ở cả hai dấu. Chỉ tràn COUNT dùng mô phỏng | [Kiểm PG qua TLS](../evidence/g9/4183949/g9.4/pg94.json) |
| STREAM-94 và LIVE-94 | 16 lượt đọc đúng 4.664 hàng, 4 lỗi dự kiến. Hủy khi đang gom nhóm, kiểm biên byte, NOCOUNT và dọn phiên. 15 lần từ chối nạp cấu hình, epoch 1 → 2 → 3, bốn lần ngắt khi có reader đang hoạt động | [Streaming](../evidence/g9/4183949/g9.4/stream94.json) · [Reload](../evidence/g9/4183949/g9.4/reload.json) · [Phiên cũ](../evidence/g9/4183949/g9.4/overlap.json) |
| BACK-94 | 503 khi ngừng tiếp nhận, reader hoàn tất, G9.3 từ chối format 4. Quay lại format 3 đọc đúng 30 + 150 ca trên hai DB không đổi dữ liệu, OID hay thời điểm khởi động | [Quay lui](../evidence/g9/4183949/g9.4/back.json) |
| Hồi quy | `fmt`, Clippy, doctest, 250 test Rust với mọi tính năng và 250 test cấu hình mặc định, 70 Python. Không cộng hai lượt Rust thành số test khác nhau. Đủ fixture cho 11 ca ignored của bộ mọi tính năng | [Rust](../evidence/g9/4183949/g9.4/features.json) · [53/53 bước](../evidence/g9/4183949/regression/functional/coverage.json) |
| Ứng dụng và image | Hai hồ sơ tĩnh, format 1/2/3 lần lượt 30/84/180. Hai image source và offline đều qua bốn format. Đối chiếu ID theo manifest | [Hai image](../evidence/g9/4183949/g9.4/images.json) · [Bản khóa hồi quy](../evidence/g9/4183949/regression/manifest.json) |

Các bước phát triển đã kiểm trước từng nhóm rồi lặp lại trên bản ghép. [Mốc S0–S4](../evidence/g9/4183949/g9.4/steps.json) ghi SHA tương ứng, số ca và trạng thái checkout khi làm. S6 kiểm lại từ cây sạch bằng đúng SHA Release của lịch hồi quy. Hồ sơ dùng SQL và bind tổng hợp của lab, không chứa dữ liệu ứng dụng thật.

## BENCH-94

[Phương pháp và ngưỡng](performance.md) · [Runner và cách khôi phục](../performance/README.md) · [Tổng hợp 14 hồ sơ](../evidence/g9/4183949/g9.4/benchmarks.json) · [Chi tiết 60 ô S6](comparisons.md)

Từ S0 đến S4 chạy đủ 75 lượt nhanh và 470 lượt hồi quy. S0 mất 45 giây cho `quick` và 719 giây cho `regression`. Bốn nhóm A/A đều nhiễu ở S0, S1, S2. S3 có hai nhóm qua hiệu chuẩn, S4 có một. Các lượt phát triển chạy trên CPU 1–3, tác vụ khác dùng 0 và 4. Máy có hạn mức bốn CPU chung. Không dùng số liệu các bước này làm thời gian chuẩn cũ để so với B. Khi đo S6 giữ máy riêng, cho cả PG, gateway và client dùng CPU 0–4, cùng hạn mức. Mỗi ca chạy lại A trong cùng đợt.

| Profile S6 | Lượt đã kiểm | Lệnh trong cửa sổ đo | Thời gian thực | Nhận định |
|---|---:|---:|---:|---|
| [quick](../evidence/g9/4183949/g9.4/bench/quick6/summary.json) | 21/21 | 11.792 | 92 giây | Chẩn đoán, không dùng kết luận hồi quy |
| [regression](../evidence/g9/4183949/g9.4/bench/reg6/summary.json) | 122/122 | 1.070.334 | 23 phút 29 giây | 2/4 nhóm A/A đạt. 4/14 ô ổn định, 10 chưa thể kết luận |
| [full](../evidence/g9/4183949/g9.4/bench/full6/summary.json) | 394/394 | 5.633.738 | 2 giờ 18 phút 12 giây | 9/12 nhóm A/A đạt. 26/46 ô ổn định, 19 chưa thể kết luận, 1 cảnh báo |

Số lệnh gồm PG trực tiếp, A/A và A/B khi có, loại các lần làm nóng và nhóm dở. Không dùng làm QPS chung. Với `full`, 18 ô bị ảnh hưởng bởi ba nhóm hiệu chuẩn chưa đạt. Ô còn lại là R16 Dapper 10 phiên. Mỗi lượt qua gateway chỉ hoàn tất 75–76 lệnh trong cửa sổ 15 giây, dưới 100. Giữ nguyên cỡ dữ liệu, số phiên và ngưỡng.

**Cảnh báo R17.** Trên L, Dapper 10 phiên, mỗi truy vấn trả 900 hàng. So với S1, tỷ số p95 B/A theo thứ tự AB, BA, AB là 1,144, 1,293 và 0,924. Trung vị tăng 14,4%. Tỷ số thông lượng trung vị là 0,977. Chỉ p95 vượt ngưỡng ở hai cặp. Không suy chi phí compiler từ chênh lệch p95 của hai driver.

**Đo lại có kiểm soát.** [43 lượt bổ sung](../evidence/g9/4183949/g9.4/follow-up.json) không thay mẫu gốc. R17 trên cùng L, SHA, CPU và 10 phiên đã qua A/A. Ba tỷ số p95 là 1,004, 1,041 và 0,896, trung vị 1,004. Tỷ số thông lượng trung vị 0,993. Cảnh báo không lặp lại. Cả ba nhóm full từng nhiễu đều qua khi chỉ đo lại A/A. Hai nhóm regression đo lại có một đạt và một vẫn nhiễu. Hiệu chuẩn lại không xác nhận các cặp A/B cũ.

**Chẩn đoán tách riêng.** [R17 trên một phiên](../evidence/g9/4183949/g9.4/r17.json) đã kiểm 20 lệnh Dapper mỗi binary, mỗi lệnh 900 hàng. Sau lượt đầu, cả 19 lượt mỗi bên dùng lại statement. Trung vị thời gian compiler S1/S6 là 148/165 µs. Từ khi bắt đầu PG đến hàng đầu là 68,492/69,659 ms, thời gian TDS toàn lệnh 73,624/73,934 ms. EXPLAIN trên SQL tham chiếu đo một lần được 124 ms với custom plan và 422 ms với generic plan. Phép đo này chỉ mô tả câu PG độc lập. Kế hoạch thực tế của SQL do gateway phát ra cần đo riêng. Không dùng số liệu một phiên để kết luận nguyên nhân chênh lệch ở 10 phiên. Phiên S1 chưa phát `setup_us` và phân rã compiler, đã ghi thiếu trường theo phiên bản.

**Bàn giao.** C chủ trì xem kế hoạch thực thi và phân bố thời gian chờ PG cho R16, R17. B đối chiếu kiểu bind và điều kiện dùng generic plan, giữ kiểm thử tràn nhánh CASE không được chọn. A kiểm thời gian chờ hàng và ghi TLS. D giữ nguyên hồ sơ gốc và [chạy lại theo nhóm](runbook.md#phép-đo-bổ-sung-khi-có-cảnh-báo) nếu thay đổi cấu hình hoặc mã. Chưa có cơ sở kết luận hồi quy bền vững hay đóng BENCH-94.

**Giới hạn so sánh.** Mốc format 3 là Release G9.3. Với format 4, A là binary Release đầu tiên qua từng nhóm từ S0–S4. Các mốc này build riêng server. B dùng bản Release của bước hồi quy build cùng các example, nên Cargo hợp nhất thêm tính năng `test-util` của Tokio. Mọi mốc đều tắt `catalog-lab` khi đo. Manifest ghim từng hash. Chưa cô lập ảnh hưởng của khác biệt phụ thuộc khi so format 4. Raw S0–S4 dùng schema ban đầu, S5 bổ sung thời gian truy vấn lạnh, hàng đầu ở Dapper/Tedious và hash dữ liệu theo PK. Không suy ra thời gian hàng đầu của EF Core hoặc PG trực tiếp.

## Sự cố và cách kiểm lại

- Lượt nhanh S0 đầu dừng ở tín hiệu sẵn sàng trong cầu nối lab. Đọc dòng endpoint đã đệm trước khi chờ worker. Lượt sau xác minh đủ 9 bước. S5 cố ý dừng ở lượt 4 rồi trở lại từ 3. Từ chối đổi SHA. S6 dừng sau A ở lượt 28/122, khôi phục từ 21, giữ 20 lượt đã khóa và lặp lại hiệu chuẩn. Không dùng các lượt dở.
- LOAD-01 mặc định trượt hai lượt 5 phiên khi chia sẻ máy, không có lỗi truy vấn. Chênh lệch p95 là 14,768 và 12,792 ms, ngưỡng 10 ms. Tạm dừng lịch khác giữa các nhóm. Giữ nguyên SHA và đối chứng, dùng `--resume`, kiểm lại riêng đạt 9/9 với mức cao nhất 2,540 ms. CI đạt 9/9 với mức cao nhất 1,766 ms. [Lịch sử](../evidence/g9/4183949/g9.4/attempts.json).
- R16 Dapper 10 phiên trên bản S1 trả 50002 trong tiền kiểm L khi đang chia sẻ máy với build và lượt khác. Khi không chạy tác vụ nặng đồng thời, vượt qua tiền kiểm trên PG, S1 và S6, rồi hoàn tất mọi lượt chính thức. Mã lỗi chung chưa đủ để xác định timeout hay nguyên nhân gốc. C cần xem chi phí JOIN theo phân bố dữ liệu và kế hoạch generic trước khi đề xuất thay đổi.
- Kiểm hồ sơ bằng bản sao thiếu ca, sai mã băm, tráo ID image và thiếu mẫu đã tính lại checksum. Công cụ phải từ chối cả bốn sai lệch. Kiểm lại review theo [sổ nhánh](../status.md#đồng-bộ-review-g94), không coi thiếu review code là đã duyệt.

Tiếp tục hoãn PERF-08, `screen` và 207 đường cũ. Staging giữ 0/11. Chưa mở kết nối ngoài lab.
