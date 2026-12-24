# G7 · Hồ sơ ban đầu trên 519a6cc

[Xem kết quả của bản tối ưu](results.md). Các quyết định dưới đây thuộc lần đo đầu.

**Đạt 10/12 tiêu chí. Giữ G6 `22b6e86` làm mốc lab.** G7 `519a6cc` đọc và đếm đúng đơn hàng qua SqlClient. Có ba lượt vượt giới hạn độ trễ. Hai tiêu chí REG-07 và LOAD-07 chưa đạt. [Staging](../g4/acceptance.md) giữ mở 0/11, chưa có lưu lượng thật.

| Phép đo | Điều kiện vi phạm | Thực tế | Trần |
|---|---|---:|---:|
| REG-07 · 256 khách | 1 phiên, lượt 3, p99 | 3,449 ms so với 2,759 ms của G5, tăng **25,01%** | +10% |
| REG-07 · 2.501 khách | 10 phiên, cỡ 1.000, lượt 1, p95 | 42,108 ms so với 36,732 ms của G5, tăng **14,64%** | +10% |
| LOAD-07 · 2.501 đơn | 10 phiên, cỡ 1.000, lượt 1, p95 | 76,552 ms so với 26,316 ms của PG, chênh **50,236 ms** | 50 ms |

[Quyết định](../evidence/g7/519a6cc/lab-20261224/decision.md) · [Manifest tổng](../evidence/g7/519a6cc/lab-20261224/manifest.json) · [Chức năng](../evidence/g7/519a6cc/lab-20261224/lab.json) · [Nhật ký đã lọc](../evidence/g7/519a6cc/lab-20261224/checks.log) · [Image](../evidence/g7/519a6cc/lab-20261224/images.log) · [Tái hiện](benchmark.md) · [Bàn giao](../status.md)

## Mã nguồn và môi trường

- Chốt [tiêu chí](acceptance.md) trên `7e0c527`, ghép bốn luồng tại `1bb2b9a`. Bổ sung điểm đồng bộ sau S3 và xác minh độ rộng cột tại **`519a6ccbce3e625506e9ee5c65553840c6f17b3b`**. Lượt chuẩn bị trên bản trước dừng ở kiểm tra mã băm khi client đổi. Toàn bộ số liệu nghiệm thu dùng bản cuối, checkout sạch.
- Kiểm mã băm hai binary Release đối chứng G5 `316658d` và G6 `22b6e86` với [hồ sơ trước](../evidence/g6/22b6e86/lab-20261223/lab.json). G7 SHA-256 `62b748f8e9768b35d282e5b7b59bed7bffbaeebe26214e37bc5f1541a678845b`. Dùng cùng binary ở hai hồ sơ. Client chức năng chạy Debug, tải chạy Release. Công cụ kế thừa G6 giữ nhãn `g6` cho vị trí **ứng viên G7** trong `legacy/reg` và `legacy/pages`. Khi hiệu chuẩn G5 cả hai nhãn đều chỉ G5.
- Debian 13, Rust 1.95.0, .NET SDK 10.0.405, Microsoft.Data.SqlClient 6.1.8, PostgreSQL 17.12 tạm. Intel Xeon Platinum 8573C, cgroup 4 CPU và 32 GiB RAM. TDS dùng TLS. Chặng PG của phép đo G6 lịch sử là NoTls trên loopback. Các bài G7 kiểm tra chứng chỉ cả hai chặng. `POSQL_MODE=staging` tại đây chỉ chọn chính sách TLS trong lab.
- Ngày 24-12-2026 UTC, hồi quy bắt đầu 02:22:37, các bài dài chạy từ 02:36:46 đến 07:24:54. Đủ 93 đường trong lịch, cộng 30 đường của năm lần hiệu chuẩn chưa đạt. Không loại lượt chậm hoặc gộp phân vị. Chấm trên số liệu trước làm tròn. Mỗi nhóm lưu manifest, tiến độ cuối, phân vị theo đường và kết quả theo [quy trình](benchmark.md).
- Không chạy SQL Server, không dùng client Rust so sánh MSSQL local, không mở staging. Workflow GitHub đã kiểm cú pháp tại lab. Chưa có kết quả CI từ xa cho ứng viên này.

## Ma trận nghiệm thu

| Mã | Kết quả | Bằng chứng |
|---|---|---|
| COMPAT-07 | Đạt | 17/17 ca G1–G3, 8 từ chối cũ và 22 từ chối G6. Thiếu biến hoặc chọn `customers-v1` đều đọc được khi chưa có Orders và từ chối 11 mẫu mới. Ba giá trị cấu hình sai bị chặn |
| SES-07 | Đạt | Hai phiên đồng thời và kết nối mới. 8 lệnh phiên, 5 lần gọi executor, 9 hàng dữ liệu, 1 lệnh bị từ chối. Kiểm byte NOCOUNT, DONE và phản hồi không tên |
| JOIN-07 | Đạt | So từng cột với [mẫu F/L](workload.md) và PG độc lập. Hai lượt L cần 11 và 4 trang, mỗi lượt có thêm K1. Tổng 17 lệnh, 5.004 hàng. Có thử 0, 256, 1.001, khóa âm, thưa và biên int |
| TYPE-07 | Đạt | BITN true/false/NULL, tên và kiểu khi rỗng, ISNULL và COUNT. 50 đơn vị UTF-16 thành công, vượt giới hạn trả 50002. Tràn int4 kiểm riêng ở PG, mô phỏng lỗi ở gateway. Không tạo hàng tỷ bản ghi |
| REJ-07 | Đạt | Sau S3, 24 lỗi 50001, 2 đối chứng, 4 hàng, 0 lỗi thực thi và 0 lệnh phiên mới. Phiên vẫn đọc được |
| MAP-07 | Đạt | 12 thay đổi về quyền và schema. Thử J2 rỗng, TOP 0, K1 và probe. Kiểm kiểu kết quả, nguồn, bảng kế thừa và mất quyền trong phiên nóng |
| LIVE-07 | Đạt | Đổi tên khách, thêm và xóa đơn giữa hai trang. Thay riêng từng bảng làm đổi OID, chuẩn bị lại khi cần, không dùng chung cache giữa phiên. Bảy cây EXPLAIN |
| CAN-07 | Đạt | Bốn ca chờ Orders và bốn ca đã truyền một phần trang với NOCOUNT OFF/ON. Hủy hoặc ngắt dọn trong 97,7–166,9 ms. CA sai dọn sau 5.182,6 ms. Phiên khác tiếp tục đọc |
| OPS-07 | Đạt | Hai image không đặc quyền trên cả hai hồ sơ, TLS, giới hạn phiên, log, số liệu và dừng. Thiếu Orders chỉ làm `/ready` của sales-v2 trả 503. Dọn xong mọi phiên thử |
| REG-07 | **Chưa đạt** | [8/9 bộ hồi quy](../evidence/g7/519a6cc/lab-20261224/legacy/reg/result.json), [11/12 cặp phân trang](../evidence/g7/519a6cc/lab-20261224/legacy/pages/result.json), [3/3 cặp cùng RPC](../evidence/g7/519a6cc/lab-20261224/compat/result.json) |
| LOAD-07 | **Chưa đạt** | [11/12 cặp đạt cả hai điều kiện](../evidence/g7/519a6cc/lab-20261224/sales/result.json). Một cặp vượt ngân sách p95 0,236 ms. Tất cả đạt thông lượng |
| BACK-07 | Đạt | Sau SIGTERM, từ chối kết nối mới sau 1,099 ms, readiness 503. G6 đọc 256 khách sau 408,961 ms. Rút phiên xong sau 425,190 ms. Mở lại 11 RPC đọc 2.501 khách, từ chối 11 mẫu G7, còn 0 phiên và 0 khóa |

## Hồi quy, image và hiệu chuẩn

- Đạt 80 test Rust thường, 6 ca Rust chạy riêng gồm phép đo compiler, hai ca PG và ba ca truyền dở. Đạt fmt, Clippy với cảnh báo thành lỗi, doc test, 30 test Python, actionlint trên bốn workflow, build hai cấu hình .NET, PostgreSQL tham chiếu, G4 và các bài chức năng [G5](../evidence/g7/519a6cc/lab-20261224/legacy/g5-lab.json), [G6](../evidence/g7/519a6cc/lab-20261224/legacy/lab.json), [G7](../evidence/g7/519a6cc/lab-20261224/lab.json). Không dùng `quick` hoặc `probe` để chấm tốc độ.
- Hai lượt LOAD-01 ngắn mỗi lượt có 9 cặp. Chênh lệch p95 truy vấn nhỏ cao nhất là [2,908 ms](../evidence/g7/519a6cc/lab-20261224/legacy/load-default.json) và [1,807 ms](../evidence/g7/519a6cc/lab-20261224/legacy/load-ci.json). Bộ 27 đường dài dùng công cụ G6, chênh lệch cao nhất 1,631 ms. Không chạy thêm bộ `load.py --full` riêng của G3 ngoài lịch G7.
- Build image từ Dockerfile và từ binary Release cục bộ. Cả hai chạy với UID/GID 65532, hệ tệp chỉ đọc, bỏ capabilities. Kiểm lệnh đọc TLS, dừng bằng SIGTERM và khởi động thiếu CA. [Chi tiết hai image](../evidence/g7/519a6cc/lab-20261224/images.log).
- Mỗi lần hiệu chuẩn dùng cùng binary ở hai vị trí. Cần 3/3 cặp trong ±10%, ít nhất 2/3 trong ±5%. Bảng ghi độ lệch p95 của vị trí B so với A. Dùng lần đạt đầu tiên của từng nhóm để chấm. Độ dao động trên cùng binary khiến việc quy nguyên nhân cho một thay đổi mã nguồn còn thiếu cơ sở.

| Bản · lần | Lượt 1 | Lượt 2 | Lượt 3 | Trong ±5% | Kết quả |
|---|---:|---:|---:|---:|---:|
| [G5 · 01](../evidence/g7/519a6cc/lab-20261224/legacy/rejected/01/result.json) | -0,96% | 4,43% | -16,28% | 2 | Loại |
| [G5 · 02](../evidence/g7/519a6cc/lab-20261224/legacy/calibration/result.json) | -0,82% | -0,35% | 1,25% | 3 | Đạt |
| [G6 · 01](../evidence/g7/519a6cc/lab-20261224/rejected/01/result.json) | 0,31% | 24,91% | 4,82% | 2 | Loại |
| [G6 · 02](../evidence/g7/519a6cc/lab-20261224/rejected/02/result.json) | 0,28% | -1,36% | 17,08% | 2 | Loại |
| [G6 · 03](../evidence/g7/519a6cc/lab-20261224/rejected/03/result.json) | -41,39% | -6,85% | 2,30% | 1 | Loại |
| [G6 · 04](../evidence/g7/519a6cc/lab-20261224/rejected/04/result.json) | -0,23% | 8,21% | -8,61% | 1 | Loại |
| [G6 · 05](../evidence/g7/519a6cc/lab-20261224/calibration/result.json) | 2,83% | 4,69% | 0,18% | 3 | Đạt |

## REG-07 · Customers mặc định và cùng RPC

**Bộ 27 đường.** Mỗi bộ ba có PG, G5 và G7 mặc định. Đơn vị độ trễ là ms. Δ nhỏ so với PG. Tỷ lệ tốc độ bằng G7 chia G5. Ngoài p99 lượt 3 ở một phiên, các điều kiện về tốc độ, p95, hàng đầu, CPU và RSS đều đạt. [Dữ liệu từng đường](../evidence/g7/519a6cc/lab-20261224/legacy/reg/trials.jsonl).

| Phiên | Lượt | p95 G5 | p95 G7 | p99 G5 | p99 G7 | Tỷ lệ p99 | Tỷ lệ tốc độ | Δ nhỏ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 2,159 | 2,074 | 3,451 | 2,816 | 81,60% | 101,89% | 0,305 |
| 1 | 2 | 2,024 | 2,061 | 2,632 | 2,744 | 104,26% | 98,89% | 0,357 |
| 1 | 3 | 2,041 | 2,075 | 2,759 | 3,449 | **125,01%** | 99,57% | 0,364 |
| 5 | 1 | 4,021 | 3,979 | 4,845 | 4,765 | 98,35% | 100,90% | 0,864 |
| 5 | 2 | 3,958 | 3,929 | 4,728 | 4,662 | 98,60% | 100,57% | 0,927 |
| 5 | 3 | 4,079 | 4,158 | 5,732 | 5,475 | 95,52% | 98,33% | 0,992 |
| 10 | 1 | 6,199 | 6,137 | 8,143 | 8,211 | 100,84% | 101,46% | 1,514 |
| 10 | 2 | 5,966 | 5,935 | 8,032 | 7,899 | 98,34% | 100,07% | 1,629 |
| 10 | 3 | 6,071 | 6,002 | 8,257 | 8,002 | 96,91% | 100,50% | 1,631 |

Ở lượt trượt, p99 tới hàng đầu là 2,273 ms so với 1,875 ms và p99 phần sau là 1,338 ms so với 1,072 ms. Hai giai đoạn được đo riêng. Lượt 1 có chiều ngược lại với p99 toàn truy vấn là 2,816 ms so với 3,451 ms. Giữ cả ba lượt.

**Bộ 24 đường phân trang.** G5 dùng TOP hằng, G7 dùng TOP tham số. Mỗi cặp yêu cầu tỷ số p95 ≤ 110% và tốc độ ≥ 90%. Tổng 232.267 lượt hoàn chỉnh. [Dữ liệu phân trang](../evidence/g7/519a6cc/lab-20261224/legacy/pages/trials.jsonl).

| Cỡ | Phiên | Lượt | p95 G5 | p95 G7 | p99 G7 | p95 G7 / gốc | Lượt/s G7 | Tỷ lệ tốc độ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 23,464 | 22,707 | 26,465 | 96,77% | 50,91 | 103,74% |
| 256 | 1 | 2 | 23,794 | 25,292 | 27,984 | 106,30% | 48,02 | 99,47% |
| 256 | 1 | 3 | 23,581 | 23,250 | 26,331 | 98,60% | 49,62 | 99,69% |
| 256 | 10 | 1 | 69,989 | 67,544 | 72,305 | 96,51% | 169,24 | 101,58% |
| 256 | 10 | 2 | 68,006 | 68,588 | 75,387 | 100,86% | 168,73 | 100,07% |
| 256 | 10 | 3 | 69,859 | 71,136 | 99,193 | 101,83% | 164,76 | 99,14% |
| 1000 | 1 | 1 | 11,910 | 11,740 | 13,956 | 98,57% | 98,59 | 99,93% |
| 1000 | 1 | 2 | 12,939 | 11,712 | 14,148 | 90,52% | 99,28 | 103,89% |
| 1000 | 1 | 3 | 11,850 | 11,932 | 15,614 | 100,69% | 98,94 | 100,51% |
| 1000 | 10 | 1 | 36,732 | 42,108 | 63,294 | **114,64%** | 323,03 | 96,30% |
| 1000 | 10 | 2 | 38,275 | 38,278 | 44,764 | 100,01% | 329,38 | 100,07% |
| 1000 | 10 | 3 | 37,210 | 37,490 | 42,727 | 100,75% | 330,60 | 99,38% |

**Cùng RPC.** Đọc Customers bằng TOP tham số ở cả G6 và G7 bật sales-v2, 10 phiên, 11 trang cho mỗi lượt. Cả ba cặp đạt. [Dữ liệu cùng RPC](../evidence/g7/519a6cc/lab-20261224/compat/trials.jsonl).

| Cỡ | Phiên | Lượt | p95 G6 | p95 G7 | p99 G7 | p95 G7 / gốc | Lượt/s G7 | Tỷ lệ tốc độ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 10 | 1 | 78,604 | 78,774 | 90,002 | 100,22% | 151,37 | 100,57% |
| 256 | 10 | 2 | 75,410 | 76,991 | 88,513 | 102,10% | 151,19 | 99,13% |
| 256 | 10 | 3 | 78,707 | 77,465 | 98,119 | 98,42% | 150,73 | 100,22% |

## LOAD-07 · Đơn hàng

K1 đếm 2.501 đơn, sau đó J1 và J2 tới trang rỗng. Cỡ 256 cần 12 lệnh, ngân sách chênh lệch p95 120 ms. Cỡ 1.000 cần 5 lệnh, ngân sách 50 ms. Thông lượng G7 phải bằng ít nhất 20% PG trong từng cặp. Mỗi đường có ít nhất 1.846 lượt trọn vẹn. Tệp JSONL lưu phân vị của từng đường, đủ để chấm lại các ngưỡng. Không lưu từng mẫu độ trễ riêng lẻ.

| Cỡ | Phiên | Lượt | p95 PG | p95 G7 | p99 G7 | Δ p95 (ms) | Lượt/s G7 | Tỷ lệ tốc độ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 13,141 | 38,244 | 48,102 | 25,103 | 30,88 | 35,05% |
| 256 | 1 | 2 | 13,389 | 37,785 | 46,134 | 24,396 | 31,39 | 36,03% |
| 256 | 1 | 3 | 13,945 | 38,752 | 49,685 | 24,807 | 30,76 | 35,60% |
| 256 | 10 | 1 | 48,828 | 121,475 | 133,731 | 72,647 | 94,69 | 36,42% |
| 256 | 10 | 2 | 48,825 | 118,632 | 128,820 | 69,807 | 96,78 | 37,06% |
| 256 | 10 | 3 | 50,045 | 120,964 | 133,042 | 70,919 | 96,81 | 37,03% |
| 1000 | 1 | 1 | 6,348 | 18,964 | 24,317 | 12,616 | 62,12 | 33,16% |
| 1000 | 1 | 2 | 6,393 | 19,040 | 24,730 | 12,647 | 61,66 | 32,95% |
| 1000 | 1 | 3 | 6,400 | 19,384 | 26,255 | 12,984 | 60,65 | 32,21% |
| 1000 | 10 | 1 | 26,316 | 76,552 | 125,496 | **50,236** | 178,23 | 33,87% |
| 1000 | 10 | 2 | 25,299 | 65,113 | 72,745 | 39,814 | 188,24 | 34,85% |
| 1000 | 10 | 3 | 25,608 | 69,130 | 84,300 | 43,522 | 183,97 | 34,39% |

G7 hoàn tất **67.010 lượt, 495.329 yêu cầu, 167.659.020 hàng** gồm K1. PG trực tiếp hoàn tất 192.535 lượt. Cả 24 đường đều khớp dữ liệu. Số lỗi, từ chối, phiên và khóa còn lại sau đo đều bằng 0. Thời gian kiểm tra dọn phiên sau khi client thoát tối đa 2,934 ms. [Tất cả phân vị, hàng/giây và tài nguyên](../evidence/g7/519a6cc/lab-20261224/sales/trials.jsonl).

### Từng bước và tài nguyên gateway

Độ trễ tính bằng ms. Rỗng là J2 cuối. CPU tính bằng mili giây CPU gateway trên 1.000 hàng nghiệp vụ. RSS là đỉnh của tiến trình. Trong tệp gốc, số liệu tài nguyên trên đường trực tiếp thuộc `sales_load`, không bao gồm PostgreSQL.

| Cỡ | Phiên | Lượt | Lượt G7 | K1 p95 | J1 p95 | J2 đầu p95 | Rỗng p95 | CPU ms/1k | RSS MiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 1.853 | 2,959 | 4,107 | 4,137 | 2,133 | 4,067 | 13,60 |
| 256 | 1 | 2 | 1.884 | 2,958 | 4,052 | 4,107 | 2,086 | 4,077 | 13,81 |
| 256 | 1 | 3 | 1.846 | 3,128 | 4,295 | 4,334 | 2,197 | 4,018 | 13,61 |
| 256 | 10 | 1 | 5.687 | 13,032 | 14,484 | 14,536 | 10,275 | 3,153 | 15,34 |
| 256 | 10 | 2 | 5.813 | 12,578 | 14,233 | 14,400 | 10,054 | 3,139 | 15,44 |
| 256 | 10 | 3 | 5.814 | 12,456 | 14,292 | 14,415 | 10,081 | 3,133 | 15,23 |
| 1000 | 1 | 1 | 3.728 | 2,974 | 5,649 | 5,440 | 2,157 | 2,799 | 13,88 |
| 1000 | 1 | 2 | 3.700 | 2,949 | 5,663 | 5,296 | 2,136 | 2,791 | 13,89 |
| 1000 | 1 | 3 | 3.640 | 3,026 | 5,738 | 5,490 | 2,233 | 2,754 | 13,87 |
| 1000 | 10 | 1 | 10.701 | 16,240 | 20,848 | 19,679 | 13,220 | 2,106 | 15,38 |
| 1000 | 10 | 2 | 11.301 | 14,643 | 18,510 | 17,841 | 11,850 | 1,990 | 15,20 |
| 1000 | 10 | 3 | 11.043 | 15,351 | 19,253 | 18,567 | 12,413 | 2,053 | 15,39 |

- Ở cặp chưa đạt, G7 có 10.701 lượt với p50/p95/p99 lần lượt 53,513/76,552/125,496 ms. PG có 31.580 lượt với 18,577/26,316/32,904 ms. Thông lượng G7 bằng 33,87% PG. Hai cặp tiếp theo chênh lệch p95 39,814 và 43,522 ms. Độ trễ cao xuất hiện cả ở K1, trang có dữ liệu và trang rỗng.
- [Phép đo prepare](../evidence/g7/519a6cc/lab-20261224/probe/trials.jsonl) riêng một phiên xác nhận ba lần chuẩn bị SELECT mỗi lượt K1 → J1 → J2 đầu. Các J2 sau dùng lại statement. Ở cỡ 1.000, 116 lượt cần 348 lần chuẩn bị và 232 lần dùng lại. Thời gian chuẩn bị trung bình ba bước lần lượt 234, 252 và 286 µs. PG trực tiếp chuẩn bị trước cả ba câu. Không dùng số đo riêng một phiên để giải thích độ trễ ở mười phiên.
- [Bảy cây EXPLAIN](../evidence/g7/519a6cc/lab-20261224/lab.json) trên L cho thấy K1 và các trang đầu, giữa dùng Hash Join và hai Seq Scan. Trang đầu cỡ 1.000 sắp xếp top-N 119 KiB, trang giữa dùng quicksort 154 KiB. Trang rỗng dùng Nested Loop và hai Index Scan. Không có shared read trong bảy cây này. Các cây thu riêng với phép đo thời gian.

## Bàn giao

1. [A](../streams/a-tds.md) và [C](../streams/c-postgres.md) đo cùng mốc thời gian tại khóa, catalog, prepare, hàng đầu và ghi TLS. So cỡ 1.000 ở 10 phiên, bao gồm cả lượt Customers. Giữ kiểm quyền, OID, giới hạn bộ nhớ và hủy.
2. [B](../streams/b-compiler.md) giữ bộ lệnh cố định, tách thời gian phân loại và bind. [D](../streams/d-integration.md) kiểm độ dao động ở 1 và 10 phiên, đối chiếu CPU bị giới hạn và thời điểm có độ trễ cao. Không kết luận nguyên nhân từ hiệu hai phân vị.
3. Giữ G6 cho Customers trong lab. Khi quay lui, dừng phát S/J/K, bỏ trang dở và mở phiên mới. Không phát lại truy vấn đơn hàng trên G6. Bản sửa phải chạy lại toàn bộ kiểm tra và 93 đường trên SHA mới. Q-01, Q-03 và Q-04 vẫn cần dữ liệu và xác nhận thật.
