# G5 · Kết quả truy vấn nhiều hàng

**Đạt 10/10 tiêu chí trong lab Customers.** Chọn `87487c0` làm mốc kỹ thuật kế tiếp. Ở 10 phiên, p95 đọc đủ 256 hàng qua SqlClient giảm **29,3%–42,2%** trong ba cặp, vượt mục tiêu 20% ở cả ba. Thông lượng truy vấn 256 hàng tăng 50,0%–60,1%, CPU gateway trên 1.000 hàng giảm 11,1%–13,4%. Mốc khôi phục là G4 `753cbb1`.

**Staging vẫn mở.** Đây là phép thử chỉ đọc với dữ liệu tổng hợp. Chưa dùng SQL Server, dữ liệu thật, driver khác hay lưu lượng ứng dụng. [Q-01, Q-03, Q-04](../g4/inputs.md) và [11 ca staging](../g4/acceptance.md) chưa đóng.

## Hồ sơ dài ngày 23-12-2026

[27 đường đo](../evidence/g5/87487c0/lab-20261223/trials.jsonl) hoàn tất trong 162,6 phút. Mỗi đường làm nóng 60 giây và đo 300 giây, cùng hai truy vấn xen kẽ. Tổng cộng **22.639.054 truy vấn đã kiểm tra**, gồm 5.366.364 qua G5. Mỗi loại truy vấn có tối thiểu 84.850 mẫu mỗi đường. Không cộng mẫu làm nóng hay gộp phân vị các lượt.

Đơn vị thời gian là ms. Ba cột độ trễ chính đều là p95 đến khi đã kiểm tra đủ 256 hàng và đóng reader. Cột tốc độ là số truy vấn 256 hàng mỗi giây của G5. Δ nhỏ là p95 truy vấn một hàng qua G5 trừ PostgreSQL trực tiếp cùng lượt.

| Phiên | Lượt | PG | G4 | G5 | Giảm p95 | Tốc độ G5 | Δ nhỏ |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 0,690 | 3,712 | 2,239 | 39,7% | 439,8 | 0,382 |
| 1 | 2 | 0,729 | 3,574 | 2,250 | 37,0% | 435,4 | 0,350 |
| 1 | 3 | 0,728 | 3,761 | 2,307 | 38,7% | 430,2 | 0,382 |
| 5 | 1 | 1,647 | 7,336 | 4,195 | 42,8% | 1.123,0 | 0,810 |
| 5 | 2 | 1,613 | 7,763 | 5,169 | 33,4% | 1.023,3 | 1,305 |
| 5 | 3 | 1,528 | 7,535 | 4,403 | 41,6% | 1.080,6 | 1,019 |
| 10 | 1 | 2,145 | 11,300 | 6,537 | 42,2% | 1.480,5 | 1,802 |
| 10 | 2 | 2,212 | 10,856 | 6,646 | 38,8% | 1.476,7 | 1,781 |
| 10 | 3 | 2,425 | 10,798 | 7,629 | 29,3% | 1.454,3 | 2,037 |

Mỗi tỷ số R bên dưới bằng G5 chia G4 cùng cặp. Với độ trễ và tài nguyên, nhỏ hơn 1 là tốt hơn. Với thông lượng, lớn hơn 1 là tốt hơn. Dùng [giá trị chưa làm tròn](../evidence/g5/87487c0/lab-20261223/result.json) để xét từng lượt.

| Phiên · lượt | R p95 hàng đầu | R p99 đọc đủ | R thông lượng | R đỉnh RSS | R CPU / 1.000 hàng |
|---|---:|---:|---:|---:|---:|
| 1 · 1 | 0,530 | 0,565 | 1,555 | 0,975 | 0,879 |
| 1 · 2 | 0,556 | 0,644 | 1,492 | 1,008 | 0,873 |
| 1 · 3 | 0,539 | 0,621 | 1,509 | 1,009 | 0,901 |
| 5 · 1 | 0,516 | 0,556 | 1,591 | 1,025 | 0,859 |
| 5 · 2 | 0,596 | 0,812 | 1,506 | 1,036 | 0,890 |
| 5 · 3 | 0,529 | 0,609 | 1,561 | 1,018 | 0,865 |
| 10 · 1 | 0,523 | 0,582 | 1,601 | 1,016 | 0,866 |
| 10 · 2 | 0,554 | 0,671 | 1,546 | 1,005 | 0,878 |
| 10 · 3 | 0,630 | 1,037 | 1,500 | 1,021 | 0,889 |

**Điểm cần theo dõi.** Ở 10 phiên lượt 3, p99 đọc đủ tăng từ 13,505 lên 13,999 ms (+3,7%). P95 truy vấn nhỏ qua G5 là 4,052 ms so với 3,872 ms qua G4. Cả hai vẫn trong ngưỡng. Giữ nguyên lượt này và theo dõi lại khi có dữ liệu ứng dụng.

## Kết luận theo tiêu chí

| Mã | Kết quả | Bằng chứng |
|---|---|---|
| BASE-05 | Đạt | Cùng G4 đạt 2/3 cặp trong ±5%, không cặp nào ngoài ±10%. Đủ 27/27 đường, kiểm SHA-256 trước và sau |
| ROW-05 | Đạt | Đủ 15 trường hợp từ 0 đến 1.000 hàng. Hai fixture 1.001 hàng đều đọc đúng TOP (1000), không TOP nhận 50002 sau 1.000 hàng và đóng phiên. Bốn ca APP-04 và tám ca từ chối SQL-04 đạt |
| PLAN-05 | Đạt | SQL, alias, NULL, bind lặp và đảo thứ tự, ONLY và mapping đúng. Phiên nóng thấy dữ liệu mới. Đổi kiểu, bỏ khóa, thu hồi quyền và thay bảng rỗng sai kiểu đều bị chặn |
| TDS-05 | Đạt | Byte và EOM của SQLBatch và RPC, giới hạn 50 đơn vị UTF-16, 25/26 ký tự ngoài BMP và lỗi muộn đúng kỳ vọng. Gói đầu 53 byte được gửi ngay |
| CAN-05 | Đạt | Ghi TLS đang chờ và PG bị khóa. ATTENTION dọn trong 178 ms, mất kết nối 105 ms, phiên còn lại đọc được. Sai CA, tên hoặc tắt TLS đều chặn hủy, dọn trong 5,063–5,124 giây nhờ timeout |
| PERF-05 | Đạt | 3/3 cặp tại 10 phiên có R ≤ 0,80. R lớn nhất trong 9 cặp là 0,707 |
| TAIL-05 | Đạt | R hàng đầu 0,516–0,630, R p99 0,556–1,037. LOAD-01 đạt 9/9 cặp với Δ nhỏ tối đa 2,037 ms |
| COST-05 | Đạt | R thông lượng 1,492–1,601, R RSS 0,975–1,036, R CPU 0,859–0,901. Đỉnh RSS G5 12.852 KiB. Không tăng ngân sách kênh, gói hay kết quả |
| OPS-05 | Đạt | Không sai dữ liệu, lỗi ngoài dự kiến hay dư phiên. Sau khi client thoát, xác nhận hết phiên trong 2,5 ms ở mọi lượt. Đạt kiểm tra image, sức chứa, health, TLS và dừng dịch vụ |
| BACK-05 | Đạt | G5 từ chối kết nối mới khi nhận SIGTERM, phiên cũ còn đọc được. Client mới kiểm đủ 256 hàng qua G4 sau 8,098 giây. Dọn sạch sau 8,302 giây. Thời gian gồm cả ca thử từ chối kết nối và mở client mới |

Chạy lại [LOAD-01 mặc định](../evidence/g5/87487c0/lab-20261223/load-01.json) và [cấu hình CI 3 + 8 giây](../evidence/g5/87487c0/lab-20261223/load-ci.json) đều đạt 9/9, Δ nhỏ tối đa lần lượt 2,533 và 1,691 ms. [Chế độ nhanh ba đường](../evidence/g5/87487c0/lab-20261223/quick/trials.jsonl) hoàn tất 27/27, chỉ dùng để kiểm tra bộ chạy.

Hồ sơ dài dùng chung hai đường PG trực tiếp và G5 của cùng lượt theo [thiết kế phép đo](benchmark.md). Cùng workload xen kẽ, driver, xác minh kết quả, giới hạn phiên, 60 giây làm nóng và 300 giây đo. Đảo thứ tự thêm G4 để so sánh ba đường. Không chạy thêm một hồ sơ hai đường 108 phút.

[Manifest](../evidence/g5/87487c0/lab-20261223/manifest.json) · [Trạng thái](../evidence/g5/87487c0/lab-20261223/progress.json) · [Quyết định](../evidence/g5/87487c0/lab-20261223/decision.md) · [Bàn giao](../status.md)

## Điều kiện và hồ sơ kiểm tra

Bản G4 ở [753cbb1](https://github.com/OrgGem/posql/commit/753cbb18b086a13251af773b3f97837cd030e13e) và ứng viên `87487c0` được build Release từ hai checkout riêng. Cùng Rust 1.95.0, .NET SDK 10.0.405, Microsoft.Data.SqlClient 6.1.8, PostgreSQL 17.12, mapping `customers-v1`. Máy Linux có hạn mức 4 CPU và 32 GiB RAM. Bộ đo dùng TDS TLS 1.2 và PostgreSQL không TLS trên loopback. Kiểm tra tích hợp TLS hai chặng chạy riêng.

- [Nhật ký hồi quy](../evidence/g5/87487c0/lab-20261223/checks.log) có 57 test thường trong Rust, tăng 7 so với G4. Compiler đạt 15, PostgreSQL 10, server 11 và TDS 21. Cả hai ca Cargo đánh dấu bỏ qua đều chạy riêng. `measure_compile` dùng Release và `postgres_stalled_tls` dùng PostgreSQL có TLS, khóa thật. Không còn ca Rust bỏ qua sau bước tích hợp.
- Kiểm tra định dạng, Clippy, doc-test, SQL tham chiếu, 12 test Python và actionlint cho cả hai workflow đều đạt. Dòng `interrupted` ở test Python là mô phỏng dừng tại bước 5/27. Kiểm tra 16 ca G1–G3 qua SqlClient, bốn biến thể APP-04 và tám câu từ chối SQL-04 đều đạt. Tám câu này không tăng bộ đếm thực thi.
- [Image từ mã nguồn](../evidence/g5/87487c0/lab-20261223/images.log) chạy với UID 65532, khởi động trên hệ tệp chỉ đọc, từ chối cấu hình thiếu CA và đọc được qua hai chặng TLS. Đã kiểm cả image đóng gói offline. [GitHub Actions](https://github.com/OrgGem/posql/actions/runs/51262163892) đạt ba job trên commit **kế hoạch** `af49a02`. Mọi số liệu ứng viên ở đây do máy lab thu.
- [Các lần trước khi chốt](../evidence/g5/af49a02/preflight/README.md) giữ dấu vết lỗi bộ thử, cảnh báo Clippy và các phép đo thăm dò. Chúng được tách khỏi kết quả dưới đây. Xem [lệnh tái hiện](benchmark.md) và [quy tắc đánh giá đã chốt](acceptance.md).

## Phân tích nguyên nhân

### Đối chứng và các thay đổi riêng

Ở 10 phiên, 256 hàng, chạy G4 ở cả hai vị trí với 15 giây làm nóng, 60 giây đo. Ba cặp p95 (ms) là 10,697 → 11,021, 11,360 → 10,659 và 10,528 → 10,550. Độ lệch tương đối +3,03%, −6,17%, +0,21%. [Đối chứng đạt](../evidence/g5/87487c0/lab-20261223/aa02/result.json) với 2/3 cặp trong ±5%, cả ba trong ±10%.

Các số sau là tỷ lệ so với G4 chạy lại trong cùng cặp. Mỗi đường của một biến thể làm nóng 5 giây và đo 15 giây. Cột CPU tính trên 1.000 hàng đã kiểm tra. Mỗi hàng bảng là một loạt độc lập, không lấy chênh giữa các loạt để ước lượng tác động cộng dồn.

| Thay đổi so với G4 | R p95 đọc đủ 256 hàng, từng cặp | R CPU, từng cặp | Diễn giải |
|---|---|---|---|
| [Chỉ A](../evidence/g5/87487c0/lab-20261223/onlyA/trials.jsonl) | 1,015 · 0,989 · 0,986 | 0,952 · 0,984 · 0,973 | p95 nằm trong mức nhiễu. Bộ ghi một lượt giảm thời gian mã hóa riêng và CPU giảm ở 3/3 cặp |
| [Chỉ C](../evidence/g5/87487c0/lab-20261223/onlyC/trials.jsonl) | 0,584 · 0,626 · 0,571 | 0,887 · 0,933 · 0,858 | Lợi ích lớn nhất đến từ giảm số lượt trao đổi trước hàng đầu. Catalog và quyền vẫn được kiểm lại |
| [Bản ghép](../evidence/g5/87487c0/lab-20261223/combined/trials.jsonl) | 0,598 · 0,549 · 0,579 | 0,872 · 0,863 · 0,846 | Cả ba p95 từ 6,108 đến 6,279 ms, CPU giảm 12,8–15,4% |

Để tái tạo biến thể, bắt đầu từ G4. Với A, thay `crates/posql-tds` và `crates/posql-server/src/{main,stream}.rs` bằng nguồn ứng viên. Với C, chỉ thay `crates/posql-postgres/src`. Dùng cùng client của ứng viên và lệnh `variant`. Các manifest ghi SHA của bộ chạy và mã băm từng binary. Bản chỉ có A và bản chỉ có C được build trong cây tạm, không phải hai commit độc lập.

- **A** giữ vòng lặp UTF-16 một lần, điền lại độ dài và loại bỏ hàng lỗi. Bộ đo bộ nhớ có TLS cho thấy thời gian ghi giảm từ 36–40 xuống 19–20 µs. Chỉ riêng thay đổi này chưa cho thấy p95 đầu cuối giảm rõ rệt. [Bằng chứng luồng A](../streams/a-tds.md).
- **B** giữ thuật toán biên dịch, chưa thêm cache. Đo riêng 20.000 lần biên dịch Customers tại bản chốt có p95 6,108 µs. Phân giải, gắn bind và sinh SQL được đo chung vì đan xen nhau. [Dữ liệu và giới hạn của B](../streams/b-compiler.md).
- **C** giữ tối đa hai statement trong một phiên, không giữ quyết định quyền hay kết quả. Catalog dùng OID hiện tại, câu SELECT có khóa riêng gồm OID, phiên bản mapping, SQL và kiểu tham số. Gửi LOCK rồi gửi truy vấn catalog ngay trên cùng kết nối, chỉ gửi SELECT sau khi đã kiểm tra cả hai phản hồi. [Các biến thể và EXPLAIN](../streams/c-postgres.md).

### Khi tăng kích thước kết quả

[Chẩn đoán một phiên](../evidence/g5/87487c0/lab-20261223/lab.json) chạy ngắn với `POSQL_PROFILE=1`. Bảng ghi các p50 thời lượng tại server theo µs. Với 256 hàng chuẩn, toàn bộ 708 mẫu đọc bảng khớp 7.755 byte và 3 gói TDS trước TLS. Các khoảng thời gian PG và TDS có thể chồng lấn. Tắt đo chi tiết trong tất cả lượt xét ngưỡng.

| Cột và cỡ | Byte / gói | PG đến hàng đầu | PG đọc hàng | Mã hóa ROW | Hoàn tất ghi TDS |
|---|---:|---:|---:|---:|---:|
| Id, Name · 1 | 74 / 2 | 670 | 149 | 0 | 923 |
| Id, Name · 16 | 473 / 2 | 754 | 260 | 1 | 1.120 |
| Id, Name · 256 | 7.755 / 3 | 813 | 768 | 15 | 1.623 |
| Id, Name · 1.000 | 30.869 / 9 | 1.027 | 2.434 | 65 | 3.437 |
| Chỉ Id · 256 | 1.324 / 2 | 761 | 596 | 7 | 1.423 |
| Id, Name dài 25 emoji từ hàng 4 · 256 | 27.227 / 8 | 732 | 910 | 45 | 1.713 |

Tại 1.000 hàng, PostgreSQL dùng Index Scan với câu trực tiếp và Seq Scan + Sort với `ASC NULLS FIRST` do compiler sinh. Cả hai câu cho cùng thứ tự vì Id là khóa chính. Đường trực tiếp và gateway còn dùng driver khác nhau. Đánh giá tác động thay đổi gateway bằng cách ghép G4 và G5 cùng SqlClient.

[Ma trận chẩn đoán 48 đường](../evidence/g5/87487c0/lab-20261223/matrix/trials.jsonl) dùng cùng SQL khi thay số hàng. Khoảng dưới đây là nhỏ nhất và lớn nhất của ba p95 từng đường. Mức giảm được tính theo từng cặp G4 và G5 trước khi lấy khoảng.

| Hàng | Phiên | G4 (ms) | G5 (ms) | Giảm p95 |
|---:|---:|---:|---:|---:|
| 1 | 1 | 2,692–2,829 | 1,458–1,464 | 45,7%–48,3% |
| 1 | 10 | 8,913–9,518 | 4,466–4,564 | 49,9%–52,1% |
| 16 | 1 | 2,939–3,044 | 1,552–1,600 | 45,6%–48,7% |
| 16 | 10 | 9,323–10,221 | 4,680–4,772 | 49,1%–53,5% |
| 256 | 1 | 3,498–4,226 | 2,112–2,175 | 37,8%–49,0% |
| 256 | 10 | 10,924–11,223 | 6,253–6,380 | 42,3%–43,2% |
| 1.000 | 1 | 5,042–5,387 | 3,628–3,818 | 26,8%–29,6% |
| 1.000 | 10 | 15,169–16,660 | 10,905–11,165 | 26,4%–34,5% |

Mức cải thiện tương đối nhỏ hơn ở 1.000 hàng. Với dữ liệu rộng, A và C nên đối chiếu thời gian chờ stream, kênh, mã hóa, ghi TLS và thời gian SqlClient đọc sau hàng đầu. Giữ nguyên trần 8 hàng chờ, 4.096 byte mỗi gói, 1.000 hàng và 1 MiB dữ liệu ước tính mỗi kết quả.
