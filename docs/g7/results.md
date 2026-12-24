# G7 · Đối chiếu mã và kết quả tạm thời

**Bản chụp sau 57/93 đường đo trên `a839330` ngày 24-12-2026.** Giữ G6 làm mốc lab. REG-07 có một cặp không đạt, LOAD-07 đang chờ chấm. Đây là tài liệu để rà soát bản đang đo. [Staging](../g4/acceptance.md) vẫn mở 0/11.

## Điểm bắt đầu cho người review

- So sánh với [lần G7 đầu](results-519a6cc.md) ở `519a6cc`. Giữ [ngưỡng](acceptance.md) tại `7e0c527`, cùng client và lịch đo. Chỉ dùng dữ liệu tổng hợp, PostgreSQL 17.12 và Microsoft.Data.SqlClient 6.1.8. Không tải SQL Server.
- A rà [cách gửi hàng](../streams/a-tds.md) khi phải chờ TLS. B kiểm [thứ tự bind](../streams/b-compiler.md) và giới hạn cú pháp. C rà [thứ tự khóa và rollback](../streams/c-postgres.md). D kiểm [số liệu](../streams/d-integration.md) và [tái hiện](benchmark.md).
- [Manifest](../evidence/g7/a839330/lab-20261224/manifest.json) · [Nhật ký](../evidence/g7/a839330/lab-20261224/checks.log) · [Hai image](../evidence/g7/a839330/lab-20261224/images.log) · [Chức năng và quay lui](../evidence/g7/a839330/lab-20261224/lab.json) · [Chẩn đoán ngoài lịch chấm](../evidence/g7/a839330/lab-20261224/diagnose.json) · [Hiệu chuẩn](../evidence/g7/a839330/lab-20261224/legacy/calibration/result.json)

## Kết quả trước khi đo

Đạt 87 test Rust thường và sáu ca riêng, 32 test Python, fmt, Clippy, doc test, actionlint bốn workflow và hai bản build .NET. Đã kiểm tra G4 đến G7, hai image với cả hai cấu hình, LOAD-01 mặc định và cấu hình CI. Build Dockerfile hết đĩa ở lần đầu. Sau khi thu hồi ba lớp cache cũ, cả hai image đều đạt. Dọn xong trong 557,882 ms khi quay lui, không còn phiên hoặc khóa thử.

## REG-07 · 256 khách

Đạt [9/9 bộ ba](../evidence/g7/a839330/lab-20261224/legacy/reg/result.json). p95 và p99 tính bằng ms, Δ nhỏ so với PG trực tiếp. Ba cặp hiệu chuẩn G5/G5 đều trong ±5%.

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

## REG-07 · Phân trang 2.501 khách

Đạt [11/12 cặp](../evidence/g7/a839330/lab-20261224/legacy/pages/result.json). Trang 256 hàng ở một phiên, lượt 1, mất 65,253 ms tại p95 so với 25,669 ms trên G5. Tỷ lệ tốc độ 65,28% dưới ngưỡng 90%. Hai lượt kế tiếp đạt. Trang rỗng và thời gian đến hàng đầu cũng tăng trong lượt 1. Chưa đủ dữ liệu để quy nguyên nhân. Giữ nguyên tất cả các lượt.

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

## Đang đo

Hiệu chuẩn G6/G6, ba cặp G6/G7 cùng RPC và 12 cặp đọc đơn hàng so với PostgreSQL trực tiếp sẽ được cập nhật sau khi chấm. Chưa có quyết định nghiệm thu mới.
