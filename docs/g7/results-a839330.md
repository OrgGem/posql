# G7 · Kết quả hiệu năng trên a839330

**Đạt 11/12 tiêu chí lab. Giữ G6 `22b6e86` làm mốc lab. Chưa đạt REG-07.** Chỉ áp dụng trong lab. [Staging](../g4/acceptance.md) tiếp tục mở 0/11.

Dùng `a839330` để tái hiện, với ba cặp chẩn đoán ngoài lịch chấm. [Xem vòng tiếp theo](results.md).

## Các lượt từng vượt giới hạn

Đối chiếu với [lần G7 ban đầu](results-519a6cc.md). Mỗi số dưới đây dùng đối chứng chạy trong cùng bộ, G5 cho Customers và PostgreSQL trực tiếp cho đơn hàng. Ngưỡng p99 của truy vấn 256 hàng và p95 phân trang là 110% đối chứng. Phân trang yêu cầu tốc độ tối thiểu 90%. Đơn hàng cỡ 1.000 có ngân sách 50 ms.

| Tải | Cỡ | Phiên | Lượt | Mốc | G5 hoặc PG (ms) | G7 (ms) | G7 so với gốc |
|---|---:|---:|---:|---:|---:|---:|---:|
| Customers | 256 | 1 | 3 | p99 | 2,707 | 2,029 | 74,95% |
| Phân trang | 256 | 1 | 1 | p95 | 25,669 | 65,253 | 254,21% · tốc độ 65,28% |
| Phân trang | 1000 | 10 | 1 | p95 | 38,632 | 34,970 | 90,52% |
| Đơn hàng | 1000 | 10 | 1 | p95 | 24,717 | 58,445 | Δ 33,728 ms |

- LOAD-06 p95 rows=256 clients=1 trial=1
- LOAD-06 rate rows=256 clients=1 trial=1

Ở cỡ 256 và một phiên, p95 cả lượt đầu là 65,253 ms so với 25,669 ms của G5. Tỷ lệ tốc độ chỉ đạt 65,28%. Hai lượt sau đạt. Trong ba lượt G7, p95 trang rỗng lần lượt là 5,802, 1,388 và 1,228 ms. Hàng đầu của trang đầu cũng chậm ở lượt 1. Không có số liệu từng công đoạn trong chính cửa sổ đó để quy nguyên nhân. Giữ nguyên lượt này.

[Quyết định](../evidence/g7/a839330/lab-20261224/decision.md) · [Manifest](../evidence/g7/a839330/lab-20261224/manifest.json) · [Chức năng và quay lui](../evidence/g7/a839330/lab-20261224/lab.json) · [Nhật ký](../evidence/g7/a839330/lab-20261224/checks.log) · [Image](../evidence/g7/a839330/lab-20261224/images.log) · [Quy trình](benchmark.md) · [Bàn giao](../status.md)

## Phạm vi và tính toàn vẹn

- Chốt [ngưỡng](acceptance.md) tại `7e0c527`. Đo trên checkout sạch `a83933099b04533c0b5454f909581b015a07ba4f`, gateway SHA-256 `9e28d7c64c0536616af68eba987e48d3aab9bf30bf204648bbaa212391274f40`. Giữ G5 `316658d` cho hồi quy cũ và G6 `22b6e86` cùng RPC và quay lui. Vị trí `g6` trong `legacy/reg` và `legacy/pages` ghi số liệu ứng viên G7 mặc định. `sales-v2` dùng cùng binary, phải bật riêng.
- Debian 13, cgroup 4 CPU và 32 GiB RAM, Rust 1.95.0, .NET SDK 10.0.405, SqlClient 6.1.8, PostgreSQL 17.12 tạm. TLS TDS, PG loopback NoTls trong bộ lịch sử. Cả hai chặng đều xác minh CA cho cùng RPC G6/G7 và đọc đơn. Không tải SQL Server, không dùng mã đối chiếu MSSQL Rust cục bộ. Chưa có nghiệm thu trên ứng dụng thật.
- Ngày 24-12-2026 UTC, từ 09:56:32 tới 14:03:14. Đủ 93 đường theo lịch, thêm 0 đường hiệu chuẩn chưa đạt. Chấm từng cặp trước khi làm tròn. Không gộp phân vị hoặc loại lượt chậm.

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
| CAN-07 | Đạt | Tám ca hủy hoặc ngắt khi đợi khóa và khi đang ghi TLS, NOCOUNT OFF/ON. Dọn trong 159,391–230,062 ms. CA sai dọn sau 5.126,360 ms |
| OPS-07 | Đạt | Hai image không đặc quyền trên cả hai hồ sơ, TLS, giới hạn phiên, log, số liệu và dừng. Thiếu Orders chỉ làm `/ready` của sales-v2 trả 503. Dọn xong mọi phiên thử |
| REG-07 | **Chưa đạt** | Đạt [9/9](../evidence/g7/a839330/lab-20261224/legacy/reg/result.json) bộ ba, [11/12](../evidence/g7/a839330/lab-20261224/legacy/pages/result.json) cặp phân trang và [3/3](../evidence/g7/a839330/lab-20261224/compat/result.json) cặp cùng RPC |
| LOAD-07 | Đạt | Đạt [12/12](../evidence/g7/a839330/lab-20261224/sales/result.json) cặp. Δ p95 nhiều nhất 60,275 / 120 ms và 34,720 / 50 ms |
| BACK-07 | Đạt | Sau SIGTERM từ chối kết nối mới sau 0,877 ms, G6 đọc 256 khách sau 525,456 ms, rút xong sau 557,882 ms. Đọc lại 2.501 khách trong 11 RPC, từ chối 11 mẫu mới. Còn 0 phiên và khóa |

## Hồi quy và hiệu chuẩn

Đạt 87 test Rust thường, 6 ca Rust chạy riêng, 32 test Python, fmt, Clippy, doc test, actionlint bốn workflow, build .NET Debug và Release, PostgreSQL tham chiếu, SqlClient G1–G4, [G5](../evidence/g7/a839330/lab-20261224/legacy/g5-lab.json), [G6](../evidence/g7/a839330/lab-20261224/legacy/lab.json) và G7. Hai image đều đạt trên cả hai hồ sơ. Sau lỗi đầy đĩa khi build Dockerfile lần đầu, D thu hồi ba lớp cache của lần build G7 cũ và build lại cùng SHA.

LOAD-01 chạy chín cặp mỗi cấu hình. Δ p95 truy vấn nhỏ cao nhất [3,188 ms](../evidence/g7/a839330/lab-20261224/legacy/load-default.json) ở mặc định và [1,976 ms](../evidence/g7/a839330/lab-20261224/legacy/load-ci.json) theo cấu hình CI. Trong hồi quy dài G7, Δ p95 cao nhất 1,733 ms.

Hai vị trí A/A chạy cùng binary. Giữ lần đầu có 3/3 cặp trong ±10% và ít nhất 2/3 trong ±5%. Bảng ghi độ lệch p95 của B so với A.

| Bản · lần | Lượt 1 | Lượt 2 | Lượt 3 | Trong ±5% | Kết quả |
|---|---:|---:|---:|---:|---:|
| [G5 · 01](../evidence/g7/a839330/lab-20261224/legacy/calibration/result.json) | -0,53% | 2,65% | -1,29% | 3 | Đạt |
| [G6 · 01](../evidence/g7/a839330/lab-20261224/calibration/result.json) | -2,15% | 6,21% | 2,17% | 2 | Đạt |

## REG-07 · Hồi quy và phân trang Customers

Truy vấn 256 hàng có p95 tối đa 88,27% G5, p99 tối đa 105,54%, thời gian tới hàng đầu ở p95 tối đa 86,81%. Tốc độ tối thiểu 110,16%, RSS tối đa 99,81%, CPU trên mỗi 1.000 hàng tối đa 87,57%. Độ trễ và Δ nhỏ tính bằng ms.

| Phiên | Lượt | p95 G5 | p95 G7 | p99 G5 | p99 G7 | Tỷ lệ p99 | Tỷ lệ tốc độ | Δ nhỏ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 2,005 | 1,676 | 2,533 | 2,060 | 81,33% | 114,19% | 0,288 |
| 1 | 2 | 1,974 | 1,731 | 2,438 | 2,573 | 105,54% | 110,37% | 0,335 |
| 1 | 3 | 2,009 | 1,697 | 2,707 | 2,029 | 74,95% | 114,27% | 0,334 |
| 5 | 1 | 4,169 | 3,680 | 4,934 | 4,725 | 95,76% | 110,44% | 1,063 |
| 5 | 2 | 4,098 | 3,527 | 4,881 | 4,228 | 86,62% | 111,67% | 0,975 |
| 5 | 3 | 4,113 | 3,527 | 4,907 | 4,276 | 87,14% | 112,26% | 0,968 |
| 10 | 1 | 6,237 | 5,462 | 8,262 | 7,767 | 94,01% | 110,71% | 1,695 |
| 10 | 2 | 6,181 | 5,395 | 8,139 | 7,149 | 87,84% | 110,16% | 1,733 |
| 10 | 3 | 6,221 | 5,359 | 8,429 | 7,219 | 85,64% | 111,47% | 1,700 |

### Phân trang 2.501 khách

| Cỡ | Phiên | Lượt | p95 G5 | p95 G7 | p99 G7 | p95 G7 / gốc | Lượt/s G7 | Tỷ lệ tốc độ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 25,669 | 65,253 | 85,273 | **254,21%** | 31,25 | 65,28% |
| 256 | 1 | 2 | 24,217 | 22,640 | 48,791 | 93,49% | 52,77 | 108,89% |
| 256 | 1 | 3 | 24,292 | 20,995 | 24,958 | 86,43% | 56,15 | 115,14% |
| 256 | 10 | 1 | 80,199 | 65,291 | 82,825 | 81,41% | 183,00 | 115,31% |
| 256 | 10 | 2 | 69,350 | 61,141 | 65,682 | 88,16% | 188,68 | 113,92% |
| 256 | 10 | 3 | 69,340 | 61,378 | 65,744 | 88,52% | 188,34 | 113,73% |
| 1000 | 1 | 1 | 12,051 | 10,385 | 12,177 | 86,18% | 113,71 | 115,93% |
| 1000 | 1 | 2 | 11,941 | 10,337 | 12,195 | 86,57% | 114,22 | 116,08% |
| 1000 | 1 | 3 | 12,188 | 10,277 | 12,191 | 84,32% | 115,22 | 117,91% |
| 1000 | 10 | 1 | 38,632 | 34,970 | 51,706 | 90,52% | 374,01 | 113,86% |
| 1000 | 10 | 2 | 37,179 | 33,018 | 37,638 | 88,81% | 380,90 | 114,04% |
| 1000 | 10 | 3 | 37,154 | 33,658 | 39,779 | 90,59% | 377,77 | 113,22% |

### Cùng RPC trên G6 và G7

| Cỡ | Phiên | Lượt | p95 G6 | p95 G7 | p99 G7 | p95 G7 / gốc | Lượt/s G7 | Tỷ lệ tốc độ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 10 | 1 | 80,202 | 67,188 | 79,411 | 83,77% | 173,32 | 116,75% |
| 256 | 10 | 2 | 79,546 | 68,531 | 77,228 | 86,15% | 172,36 | 116,29% |
| 256 | 10 | 3 | 78,313 | 68,288 | 80,329 | 87,20% | 170,63 | 114,11% |

## LOAD-07 · Đếm và đọc 2.501 đơn

Qua G7, 74.723 lượt hoàn chỉnh, 548.685 yêu cầu, 186.956.946 hàng đã kiểm gồm cả K1. Không lỗi, từ chối hay khóa còn lại. So với PG trực tiếp, tỷ lệ thông lượng thấp nhất 36,29% so với sàn 20%. Mỗi lượt 12 hoặc 5 yêu cầu, ngân sách Δ p95 tương ứng 120 hoặc 50 ms.

| Cỡ | Phiên | Lượt | p95 PG | p95 G7 | p99 G7 | Δ p95 (ms) | Lượt/s G7 | Tỷ lệ tốc độ |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 15,942 | 33,700 | 50,853 | 17,758 | 34,41 | 42,92% |
| 256 | 1 | 2 | 13,851 | 33,397 | 38,979 | 19,546 | 34,69 | 41,16% |
| 256 | 1 | 3 | 13,312 | 35,703 | 46,604 | 22,391 | 33,19 | 36,89% |
| 256 | 10 | 1 | 50,396 | 110,078 | 118,833 | 59,682 | 104,76 | 40,98% |
| 256 | 10 | 2 | 51,439 | 111,714 | 122,874 | 60,275 | 104,47 | 41,33% |
| 256 | 10 | 3 | 51,960 | 110,717 | 120,103 | 58,757 | 104,97 | 41,64% |
| 1000 | 1 | 1 | 6,374 | 17,419 | 24,108 | 11,045 | 68,07 | 36,29% |
| 1000 | 1 | 2 | 6,485 | 17,135 | 21,185 | 10,650 | 68,23 | 36,65% |
| 1000 | 1 | 3 | 6,478 | 17,403 | 22,706 | 10,925 | 68,85 | 37,01% |
| 1000 | 10 | 1 | 24,717 | 58,445 | 64,558 | 33,728 | 208,58 | 38,82% |
| 1000 | 10 | 2 | 24,493 | 59,213 | 68,757 | 34,720 | 207,58 | 38,26% |
| 1000 | 10 | 3 | 25,015 | 59,162 | 65,422 | 34,147 | 206,91 | 38,44% |

### Chi phí từng bước qua gateway

Độ trễ p95 theo ms. CPU ghi theo ms trên 1.000 hàng. Các tệp [đơn hàng](../evidence/g7/a839330/lab-20261224/sales/trials.jsonl), [phân trang](../evidence/g7/a839330/lab-20261224/legacy/pages/trials.jsonl), [cùng RPC](../evidence/g7/a839330/lab-20261224/compat/trials.jsonl) và [256 khách](../evidence/g7/a839330/lab-20261224/legacy/reg/trials.jsonl) lưu cả p50, p95, p99, số mẫu và RSS. Xem p99 như số chẩn đoán nếu dưới 1.000 mẫu.

| Cỡ | Phiên | Lượt | Lượt G7 | K1 p95 | J1 p95 | J2 đầu p95 | Rỗng p95 | CPU ms/1k | RSS MiB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 256 | 1 | 1 | 2.065 | 2,761 | 3,744 | 3,756 | 1,880 | 3,479 | 13,66 |
| 256 | 1 | 2 | 2.082 | 2,720 | 3,705 | 3,739 | 1,839 | 3,443 | 13,84 |
| 256 | 1 | 3 | 1.992 | 2,919 | 3,984 | 3,940 | 1,929 | 3,605 | 13,77 |
| 256 | 10 | 1 | 6.291 | 11,933 | 13,625 | 13,659 | 9,322 | 2,704 | 15,06 |
| 256 | 10 | 2 | 6.275 | 12,019 | 13,824 | 13,739 | 9,317 | 2,689 | 15,02 |
| 256 | 10 | 3 | 6.305 | 12,091 | 13,570 | 13,594 | 9,184 | 2,673 | 14,99 |
| 1000 | 1 | 1 | 4.085 | 2,800 | 5,120 | 4,882 | 1,993 | 2,319 | 13,78 |
| 1000 | 1 | 2 | 4.094 | 2,797 | 5,112 | 4,832 | 1,949 | 2,325 | 13,85 |
| 1000 | 1 | 3 | 4.132 | 2,791 | 5,073 | 4,755 | 1,923 | 2,301 | 13,93 |
| 1000 | 10 | 1 | 12.520 | 13,360 | 16,861 | 16,268 | 10,602 | 1,693 | 15,28 |
| 1000 | 10 | 2 | 12.462 | 13,422 | 17,077 | 16,550 | 10,619 | 1,688 | 15,36 |
| 1000 | 10 | 3 | 12.420 | 13,535 | 17,153 | 16,319 | 10,732 | 1,684 | 15,36 |

[Thử riêng một phiên](../evidence/g7/a839330/lab-20261224/probe/trials.jsonl) ghi số lần chuẩn bị SELECT khi đổi K1 → J1 → J2. Cỡ 256 có 59 lượt, chuẩn bị 177 lần và dùng lại 531 lần. Cỡ 1000 có 72 lượt, chuẩn bị 216 lần và dùng lại 144 lần. Dùng lại J2 cho đến trang rỗng. Không lưu kết quả hoặc quyết định quyền. Bảy cây EXPLAIN nằm trong [hồ sơ PG](../evidence/g7/a839330/lab-20261224/lab.json).

## Chẩn đoán ngoài lịch chấm

[Tệp chẩn đoán](../evidence/g7/a839330/lab-20261224/diagnose.json) ghi các lượt 8 giây làm nóng và 15 giây đo với profile bật. Hai cột đầu sau SHA là độ trễ phía client. Bốn công đoạn ghi p95 theo µs. Biên dịch tính trên mọi yêu cầu, ba cột sau chỉ tính các trang đủ cỡ. CPU của toàn cgroup gồm cả tiến trình khác. Không cộng các phân vị hoặc dùng chẩn đoán để thay số chấm.

| Tải | SHA | p95 ms | p99 ms | Biên dịch | PG | Mã hóa | Ghi | Kỳ CPU bị hạn chế |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| reg 1 × 256 | 519a6cc | 2,297 | 3,462 | 64 | 1995 | 21 | 108 | 0/150 |
| reg 1 × 256 | a839330 | 1,962 | 2,334 | 63 | 1670 | 20 | 110 | 0/150 |
| pages 10 × 1000 | a839330 | 36,520 | 40,019 | 174 | 11150 | 176 | 575 | 91/150 |
| pages 10 × 1000 | 519a6cc | 40,085 | 43,486 | 182 | 12138 | 180 | 529 | 77/150 |
| sales 10 × 1000 | 519a6cc | 65,928 | 71,380 | 439 | 16665 | 260 | 719 | 13/150 |
| sales 10 × 1000 | a839330 | 61,804 | 77,564 | 421 | 15634 | 199 | 710 | 15/151 |

## Bàn giao

- [A](../streams/a-tds.md) giữ cửa sổ tám hàng, đo riêng hàng đầu và kiểm hủy khi TLS bị chặn.
- [B](../streams/b-compiler.md) giữ thứ tự bind, cách tính giới hạn UTF-16 và các ca từ chối. Không thêm cache theo giá trị.
- [C](../streams/c-postgres.md) kiểm quyền và OID từng trang, chờ rollback trước khi phục vụ tiếp. `lock_us` gồm BEGIN và LOCK, `catalog_us` chỉ là thời gian còn chờ sau batch.
- [D](../streams/d-integration.md) giữ nguyên đối chứng, lịch đo và các lần chưa đạt. Chờ Q-01, Q-03, Q-04 trong [phiếu staging](../g4/inputs.md).
