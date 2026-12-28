# BENCH-96 · Các phép so sánh và cách kiểm lại

[Kết quả lab](results.md) · [Ngưỡng và lịch](performance.md) · [Lệnh chạy](runbook.md) · [Tổng hợp](../evidence/g9/b33ee2c/g9.6/benchmarks.json) · [Mẫu gốc](../evidence/g9/b33ee2c/g9.6/bench)

Mỗi dòng so sánh ghi ba tỷ số p95 và ba tỷ số lệnh/giây B/A theo đúng cặp AB, BA, AB. Hai số giữa cột trung vị lần lượt là p95 và thông lượng. Dấu chấm phân cách phần thập phân. Phân loại dùng số chưa làm tròn. Mỗi nhóm hiệu chuẩn đo lại cùng A ba lần, có đảo thứ tự. Cột A/A ghi ba tỷ số p95 của nhóm đó. `n` là số lệnh tối thiểu trên một phía của sáu lượt A/B, không tính PG. Xem `summary.json` và `manifest.json` theo thứ tự để tra p50, p95, p99, thời gian tới hàng đầu nếu driver quan sát được, số lệnh và hàng mỗi giây cho từng lượt. P99 dưới 1.000 mẫu chỉ dùng chẩn đoán.

- `initial` do A và B trùng SHA-256. D giữ mốc đầu, chỉ so lại khi có bản B khác đã qua cùng bộ ca. Trùng hash không xác nhận tăng tốc hay hồi quy.
- `inconclusive` được ghi kèm nguyên nhân. D kiểm nhiễu máy và tài nguyên PG cùng C, dành máy riêng và chạy lại **cả profile** bằng đúng cỡ, binary và lịch trong một thư mục mới. Giữ lại hồ sơ này. Không ghép riêng các cặp đạt.
- `warning` giao A đo thời gian tới hàng đầu và ghi TLS, B tách parse, resolve, emit và slot, C xem cache, số dòng và kế hoạch, D lặp cả profile sau khi xử lý. `stable` chỉ có giá trị trong cấu hình của ô đó.
- Hiệu chuẩn đạt khi mỗi phía đủ 100 lệnh, ba tỷ số p95 nằm trong [0,90–1,10] và ít nhất hai thuộc [0,95–1,05]. Khi đủ điều kiện so, hai cặp p95 trên 1,10 hoặc hai cặp thông lượng dưới 0,90 sẽ cảnh báo. Các mã `quick` chỉ đo B, không phải ô so cặp.

## S0 · control

[1 ô](../evidence/g9/b33ee2c/g9.6/bench/control0/summary.json) · 1 inconclusive

| Client × phiên | Mã | A | A/A p95 | n | p95 B/A | Lệnh/giây B/A | Trung vị | Kết luận |
|---|---|---|---|---:|---|---|---|---|
| dapper × 10 | R16v5 | v5 | 0.830 / 1.283 / 0.911 | 12496 | 1.454 / 0.975 / 0.743 | 0.725 / 1.030 / 1.315 | 0.975 / 1.030 | inconclusive · A/A nhiễu |

## S5 · regression

[20 ô](../evidence/g9/b33ee2c/g9.6/bench/regression5/summary.json) · 18 inconclusive, 2 initial

| Client × phiên | Mã | A | A/A p95 | n | p95 B/A | Lệnh/giây B/A | Trung vị | Kết luận |
|---|---|---|---|---:|---|---|---|---|
| dapper × 1 | R16v6 | S0 | 1.724 / 0.801 / 2.290 | 611 | 1.019 / 0.714 / 0.559 | 1.046 / 1.360 / 1.427 | 0.714 / 1.360 | inconclusive · A/A nhiễu |
| dapper × 1 | R35 | S1 | 0.673 / 0.962 / 0.686 | 361 | 1.144 / 2.043 / 1.080 | 0.977 / 0.785 / 1.013 | 1.144 / 0.977 | inconclusive · A/A nhiễu |
| dapper × 1 | R42 | S1 | 0.673 / 0.962 / 0.686 | 440 | 1.202 / 0.400 / 1.418 | 0.925 / 1.892 / 0.801 | 1.202 / 0.925 | inconclusive · A/A nhiễu |
| dapper × 1 | O42 | S1 | 0.673 / 0.962 / 0.686 | 336 | 1.627 / 0.871 / 0.943 | 0.571 / 1.171 / 1.124 | 0.943 / 1.124 | inconclusive · A/A nhiễu |
| dapper × 1 | R36 | S2 | 1.120 / 0.824 / 0.879 | 402 | 0.834 / 0.617 / 0.547 | 1.148 / 1.773 / 1.922 | 0.617 / 1.773 | inconclusive · A/A nhiễu |
| dapper × 1 | R37 | S2 | 1.120 / 0.824 / 0.879 | 472 | 1.022 / 0.752 / 0.842 | 0.944 / 1.343 / 1.102 | 0.842 / 1.102 | inconclusive · A/A nhiễu |
| dapper × 1 | R38 | S2 | 1.120 / 0.824 / 0.879 | 214 | 1.226 / 1.747 / 0.716 | 0.774 / 0.545 / 1.352 | 1.226 / 0.774 | inconclusive · A/A nhiễu |
| dapper × 1 | R39 | S3 | 0.735 / 0.874 / 0.783 | 681 | 0.916 / 1.367 / 0.473 | 0.992 / 0.710 / 1.733 | 0.916 / 0.992 | inconclusive · A/A nhiễu |
| dapper × 1 | R40 | S3 | 0.735 / 0.874 / 0.783 | 931 | 0.862 / 1.346 / 1.277 | 1.045 / 0.776 / 0.769 | 1.277 / 0.776 | inconclusive · A/A nhiễu |
| dapper × 1 | R41 | S4 | 1.285 / 0.872 / 1.384 | 747 | 0.628 / 0.947 / 0.482 | 1.330 / 1.101 / 1.761 | 0.628 / 1.330 | initial · trùng hash |
| dapper × 10 | R16v6 | S0 | 0.665 / 1.094 / 1.021 | 2505 | 0.941 / 0.778 / 0.982 | 1.008 / 1.272 / 0.978 | 0.941 / 1.008 | inconclusive · A/A nhiễu |
| dapper × 10 | R35 | S1 | 0.800 / 1.209 / 1.037 | 2328 | 1.089 / 0.707 / 1.488 | 0.880 / 1.206 / 0.714 | 1.089 / 0.880 | inconclusive · A/A nhiễu |
| dapper × 10 | R42 | S1 | 0.800 / 1.209 / 1.037 | 3090 | 0.965 / 0.871 / 0.877 | 1.027 / 1.037 / 1.108 | 0.877 / 1.037 | inconclusive · A/A nhiễu |
| dapper × 10 | O42 | S1 | 0.800 / 1.209 / 1.037 | 1652 | 1.652 / 0.702 / 0.874 | 0.715 / 1.372 / 1.170 | 0.874 / 1.170 | inconclusive · A/A nhiễu |
| dapper × 10 | R36 | S2 | 0.657 / 0.901 / 1.006 | 4571 | 0.945 / 1.259 / 0.942 | 1.082 / 0.913 / 1.012 | 0.945 / 1.012 | inconclusive · A/A nhiễu |
| dapper × 10 | R37 | S2 | 0.657 / 0.901 / 1.006 | 2947 | 1.109 / 1.251 / 1.068 | 0.904 / 0.920 / 0.940 | 1.109 / 0.920 | inconclusive · A/A nhiễu |
| dapper × 10 | R38 | S2 | 0.657 / 0.901 / 1.006 | 1991 | 1.108 / 0.737 / 0.975 | 0.916 / 1.202 / 1.003 | 0.975 / 1.003 | inconclusive · A/A nhiễu |
| dapper × 10 | R39 | S3 | 0.884 / 1.303 / 1.233 | 6141 | 1.076 / 0.924 / 1.010 | 0.939 / 1.046 / 0.966 | 1.010 / 0.966 | inconclusive · A/A nhiễu |
| dapper × 10 | R40 | S3 | 0.884 / 1.303 / 1.233 | 5643 | 1.196 / 1.201 / 0.761 | 0.943 / 0.896 / 1.316 | 1.196 / 0.943 | inconclusive · A/A nhiễu |
| dapper × 10 | R41 | S4 | 1.130 / 0.971 / 1.323 | 6414 | 1.178 / 0.967 / 1.153 | 0.946 / 1.023 / 0.916 | 1.153 / 0.946 | initial · trùng hash |

## S6 · control

[1 ô](../evidence/g9/b33ee2c/g9.6/bench/control6/summary.json) · 1 inconclusive

| Client × phiên | Mã | A | A/A p95 | n | p95 B/A | Lệnh/giây B/A | Trung vị | Kết luận |
|---|---|---|---|---:|---|---|---|---|
| dapper × 10 | R16v5 | v5 | 0.933 / 1.374 / 1.183 | 8034 | 0.770 / 0.644 / 1.107 | 1.230 / 1.396 / 0.919 | 0.770 / 1.230 | inconclusive · A/A nhiễu |

## S6 · regression

[20 ô](../evidence/g9/b33ee2c/g9.6/bench/regression6/summary.json) · 18 inconclusive, 2 initial

| Client × phiên | Mã | A | A/A p95 | n | p95 B/A | Lệnh/giây B/A | Trung vị | Kết luận |
|---|---|---|---|---:|---|---|---|---|
| dapper × 1 | R16v6 | S0 | 0.982 / 0.862 / 1.265 | 527 | 0.964 / 0.534 / 1.465 | 0.980 / 1.302 / 0.705 | 0.964 / 0.980 | inconclusive · A/A nhiễu |
| dapper × 1 | R35 | S1 | 1.448 / 0.956 / 0.553 | 526 | 0.796 / 0.627 / 0.388 | 1.328 / 1.402 / 1.788 | 0.627 / 1.402 | inconclusive · A/A nhiễu |
| dapper × 1 | R42 | S1 | 1.448 / 0.956 / 0.553 | 522 | 1.075 / 0.855 / 1.858 | 0.911 / 1.092 / 0.628 | 1.075 / 0.911 | inconclusive · A/A nhiễu |
| dapper × 1 | O42 | S1 | 1.448 / 0.956 / 0.553 | 520 | 1.135 / 0.762 / 0.841 | 0.925 / 1.155 / 1.122 | 0.841 / 1.122 | inconclusive · A/A nhiễu |
| dapper × 1 | R36 | S2 | 0.929 / 2.040 / 1.285 | 563 | 2.743 / 1.031 / 0.694 | 0.495 / 1.028 / 1.344 | 1.031 / 1.028 | inconclusive · A/A nhiễu |
| dapper × 1 | R37 | S2 | 0.929 / 2.040 / 1.285 | 431 | 0.935 / 0.666 / 0.962 | 1.189 / 1.262 / 1.151 | 0.935 / 1.189 | inconclusive · A/A nhiễu |
| dapper × 1 | R38 | S2 | 0.929 / 2.040 / 1.285 | 174 | 1.080 / 0.869 / 2.002 | 1.025 / 1.204 / 0.559 | 1.080 / 1.025 | inconclusive · A/A nhiễu |
| dapper × 1 | R39 | S3 | 1.125 / 1.084 / 1.382 | 579 | 0.641 / 0.666 / 1.351 | 1.583 / 1.666 / 0.803 | 0.666 / 1.583 | inconclusive · A/A nhiễu |
| dapper × 1 | R40 | S3 | 1.125 / 1.084 / 1.382 | 683 | 1.226 / 0.686 / 0.535 | 0.629 / 1.507 / 1.804 | 0.686 / 1.507 | inconclusive · A/A nhiễu |
| dapper × 1 | R41 | S4 | 0.699 / 1.000 / 0.454 | 675 | 0.842 / 1.012 / 0.791 | 1.067 / 0.930 / 1.286 | 0.842 / 1.067 | initial · trùng hash |
| dapper × 10 | R16v6 | S0 | 0.978 / 1.836 / 1.495 | 3715 | 1.058 / 0.759 / 0.678 | 0.893 / 1.283 / 1.261 | 0.759 / 1.261 | inconclusive · A/A nhiễu |
| dapper × 10 | R35 | S1 | 1.377 / 0.991 / 0.550 | 2273 | 0.941 / 0.877 / 0.792 | 1.016 / 1.059 / 1.037 | 0.877 / 1.037 | inconclusive · A/A nhiễu |
| dapper × 10 | R42 | S1 | 1.377 / 0.991 / 0.550 | 2435 | 0.743 / 1.055 / 1.435 | 1.081 / 0.933 / 0.811 | 1.055 / 0.933 | inconclusive · A/A nhiễu |
| dapper × 10 | O42 | S1 | 1.377 / 0.991 / 0.550 | 2004 | 0.864 / 0.629 / 0.868 | 1.071 / 1.405 / 0.988 | 0.864 / 1.071 | inconclusive · A/A nhiễu |
| dapper × 10 | R36 | S2 | 1.424 / 0.729 / 1.081 | 3821 | 0.902 / 0.781 / 0.882 | 1.064 / 1.277 / 1.098 | 0.882 / 1.098 | inconclusive · A/A nhiễu |
| dapper × 10 | R37 | S2 | 1.424 / 0.729 / 1.081 | 1353 | 0.757 / 0.872 / 0.689 | 1.243 / 1.167 / 1.449 | 0.757 / 1.243 | inconclusive · A/A nhiễu |
| dapper × 10 | R38 | S2 | 1.424 / 0.729 / 1.081 | 1252 | 0.896 / 0.988 / 0.846 | 0.888 / 0.979 / 1.146 | 0.896 / 0.979 | inconclusive · A/A nhiễu |
| dapper × 10 | R39 | S3 | 0.678 / 1.127 / 0.692 | 2853 | 0.687 / 1.022 / 0.851 | 1.215 / 0.960 / 1.138 | 0.851 / 1.138 | inconclusive · A/A nhiễu |
| dapper × 10 | R40 | S3 | 0.678 / 1.127 / 0.692 | 3352 | 1.155 / 1.145 / 1.612 | 0.912 / 0.890 / 0.685 | 1.155 / 0.890 | inconclusive · A/A nhiễu |
| dapper × 10 | R41 | S4 | 2.465 / 2.080 / 1.732 | 1434 | 1.172 / 1.015 / 1.643 | 0.792 / 1.246 / 0.543 | 1.172 / 0.792 | initial · trùng hash |

## S6 · full

[34 ô](../evidence/g9/b33ee2c/g9.6/bench/full6/summary.json) · 28 inconclusive, 4 initial, 1 stable, 1 warning

| Client × phiên | Mã | A | A/A p95 | n | p95 B/A | Lệnh/giây B/A | Trung vị | Kết luận |
|---|---|---|---|---:|---|---|---|---|
| dapper × 1 | R16v6 | S0 | 0.778 / 0.812 / 1.228 | 107 | 1.161 / 1.137 / 0.636 | 0.959 / 0.947 / 1.321 | 1.137 / 0.959 | inconclusive · A/A nhiễu |
| dapper × 1 | R35 | S1 | 1.468 / 0.869 / 1.043 | 303 | 0.640 / 0.554 / 0.868 | 1.402 / 1.370 / 1.337 | 0.640 / 1.370 | inconclusive · A/A nhiễu |
| dapper × 1 | R42 | S1 | 1.468 / 0.869 / 1.043 | 295 | 0.860 / 1.124 / 1.181 | 1.046 / 0.799 / 0.923 | 1.124 / 0.923 | inconclusive · A/A nhiễu |
| dapper × 1 | O42 | S1 | 1.468 / 0.869 / 1.043 | 199 | 1.116 / 0.924 / 0.961 | 0.944 / 1.048 / 1.201 | 0.961 / 1.048 | inconclusive · A/A nhiễu |
| dapper × 1 | R36 | S2 | 1.734 / 0.865 / 0.887 | 669 | 1.037 / 0.942 / 0.952 | 1.032 / 1.162 / 1.016 | 0.952 / 1.032 | inconclusive · A/A nhiễu |
| dapper × 1 | R37 | S2 | 1.734 / 0.865 / 0.887 | 132 | 0.829 / 0.846 / 0.708 | 1.102 / 1.012 / 1.193 | 0.829 / 1.102 | inconclusive · A/A nhiễu |
| dapper × 1 | R38 | S2 | 1.734 / 0.865 / 0.887 | 137 | 0.709 / 0.743 / 1.435 | 1.289 / 1.177 / 0.793 | 0.743 / 1.177 | inconclusive · A/A nhiễu |
| dapper × 1 | R39 | S3 | 0.998 / 0.771 / 0.936 | 493 | 1.046 / 1.188 / 1.656 | 0.993 / 0.833 / 0.793 | 1.188 / 0.833 | inconclusive · A/A nhiễu |
| dapper × 1 | R40 | S3 | 0.998 / 0.771 / 0.936 | 717 | 0.921 / 0.661 / 0.653 | 1.239 / 1.416 / 1.293 | 0.661 / 1.293 | inconclusive · A/A nhiễu |
| dapper × 1 | R41 | S4 | 1.595 / 1.395 / 1.051 | 1074 | 1.037 / 0.917 / 0.876 | 0.851 / 1.379 / 1.128 | 0.917 / 1.128 | initial · trùng hash |
| dapper × 10 | R16v6 | S0 | 0.620 / 1.237 / 0.918 | 285 | 1.005 / 1.095 / 1.650 | 1.061 / 0.907 / 0.689 | 1.095 / 0.907 | inconclusive · A/A nhiễu |
| dapper × 10 | R35 | S1 | 0.871 / 1.626 / 0.671 | 723 | 1.043 / 0.663 / 1.532 | 0.962 / 1.167 / 0.684 | 1.043 / 0.962 | inconclusive · A/A nhiễu |
| dapper × 10 | R42 | S1 | 0.871 / 1.626 / 0.671 | 872 | 1.521 / 1.224 / 1.221 | 0.820 / 0.824 / 0.824 | 1.224 / 0.824 | inconclusive · A/A nhiễu |
| dapper × 10 | O42 | S1 | 0.871 / 1.626 / 0.671 | 637 | 1.304 / 0.719 / 0.699 | 0.809 / 1.257 / 1.357 | 0.719 / 1.257 | inconclusive · A/A nhiễu |
| dapper × 10 | R36 | S2 | 1.012 / 1.116 / 1.052 | 2309 | 0.805 / 0.652 / 1.049 | 1.276 / 1.466 / 0.965 | 0.805 / 1.276 | inconclusive · A/A nhiễu |
| dapper × 10 | R37 | S2 | 1.012 / 1.116 / 1.052 | 439 | 0.967 / 0.831 / 1.070 | 1.025 / 1.113 / 0.855 | 0.967 / 1.025 | inconclusive · A/A nhiễu |
| dapper × 10 | R38 | S2 | 1.012 / 1.116 / 1.052 | 225 | 0.937 / 2.132 / 0.978 | 1.079 / 0.631 / 1.031 | 0.978 / 1.031 | inconclusive · A/A nhiễu |
| dapper × 10 | R39 | S3 | 0.914 / 0.649 / 0.857 | 1615 | 1.297 / 0.917 / 0.843 | 0.894 / 1.000 / 1.172 | 0.917 / 1.000 | inconclusive · A/A nhiễu |
| dapper × 10 | R40 | S3 | 0.914 / 0.649 / 0.857 | 3004 | 0.830 / 0.736 / 1.496 | 1.196 / 1.232 / 0.774 | 0.830 / 1.196 | inconclusive · A/A nhiễu |
| dapper × 10 | R41 | S4 | 1.203 / 1.002 / 0.965 | 5240 | 0.626 / 0.866 / 1.201 | 1.340 / 1.059 / 0.922 | 0.866 / 1.059 | initial · trùng hash |
| linq × 1 | R35 | S1 | 1.039 / 1.158 / 0.641 | 336 | 0.807 / 0.891 / 0.664 | 1.254 / 1.112 / 1.460 | 0.807 / 1.254 | inconclusive · A/A nhiễu |
| linq × 1 | R40 | S3 | 1.703 / 0.681 / 0.797 | 808 | 1.434 / 0.884 / 0.997 | 0.765 / 1.125 / 1.036 | 0.997 / 1.036 | inconclusive · A/A nhiễu |
| linq × 1 | R41 | S4 | 0.675 / 0.759 / 1.890 | 843 | 0.792 / 0.933 / 1.479 | 1.266 / 1.185 / 0.565 | 0.933 / 1.185 | initial · trùng hash |
| linq × 10 | R35 | S1 | 0.418 / 1.571 / 0.681 | 785 | 0.932 / 1.049 / 1.132 | 1.144 / 0.887 / 1.077 | 1.049 / 1.077 | inconclusive · A/A nhiễu |
| linq × 10 | R40 | S3 | 1.812 / 0.762 / 0.982 | 2910 | 0.904 / 1.053 / 0.830 | 1.050 / 0.828 / 1.123 | 0.904 / 1.050 | inconclusive · A/A nhiễu |
| linq × 10 | R41 | S4 | 1.386 / 0.605 / 1.070 | 5576 | 0.725 / 1.062 / 0.812 | 1.226 / 0.884 / 1.202 | 0.812 / 1.202 | initial · trùng hash |
| tedious × 1 | R42 | S1 | 0.835 / 0.894 / 1.344 | 267 | 1.013 / 1.574 / 1.172 | 1.071 / 0.754 / 1.030 | 1.172 / 1.030 | inconclusive · A/A nhiễu |
| tedious × 1 | O42 | S1 | 0.835 / 0.894 / 1.344 | 199 | 0.885 / 0.967 / 1.020 | 1.062 / 1.097 / 1.080 | 0.967 / 1.080 | inconclusive · A/A nhiễu |
| tedious × 1 | R36 | S2 | 0.996 / 0.971 / 0.977 | 562 | 1.099 / 1.308 / 1.534 | 0.845 / 0.830 / 0.748 | 1.308 / 0.830 | warning |
| tedious × 1 | R38 | S2 | 0.996 / 0.971 / 0.977 | 112 | 1.350 / 0.937 / 0.849 | 0.826 / 1.050 / 1.277 | 0.937 / 1.050 | stable |
| tedious × 10 | R42 | S1 | 0.923 / 0.889 / 1.359 | 1151 | 0.919 / 0.823 / 1.229 | 1.012 / 1.188 / 0.959 | 0.919 / 1.012 | inconclusive · A/A nhiễu |
| tedious × 10 | O42 | S1 | 0.923 / 0.889 / 1.359 | 813 | 1.212 / 0.802 / 0.853 | 0.900 / 1.090 / 1.094 | 0.853 / 1.090 | inconclusive · A/A nhiễu |
| tedious × 10 | R36 | S2 | 0.873 / 0.981 / 1.023 | 2913 | 1.342 / 1.087 / 0.993 | 0.792 / 0.940 / 1.057 | 1.087 / 0.940 | inconclusive · A/A nhiễu |
| tedious × 10 | R38 | S2 | 0.873 / 0.981 / 1.023 | 324 | 1.015 / 1.314 / 0.794 | 0.993 / 0.897 / 1.124 | 1.015 / 0.993 | inconclusive · A/A nhiễu |

## Chi phí đọc tiếp ở S6

So cùng binary B, cỡ, client và số phiên. Mỗi số là trung vị của ba lượt B. Hai truy vấn lấy cùng 100 hàng. R42 giả định ứng dụng đã biết khóa cuối. Bảng không tính chi phí tìm khóa đó. Các lượt O42 và R42 độc lập, không dùng làm cặp A/B.

| Profile | Client × phiên | R42 p95 ms | O42 p95 ms | R42 lệnh/s | O42 lệnh/s |
|---|---|---:|---:|---:|---:|
| regression6 | dapper × 1 | 17.16 | 21.62 | 102.06 | 85.80 |
| regression6 | dapper × 10 | 44.56 | 36.69 | 375.26 | 388.35 |
| full6 | dapper × 1 | 67.21 | 99.97 | 21.38 | 16.31 |
| full6 | dapper × 10 | 282.49 | 286.43 | 63.70 | 54.49 |
| full6 | tedious × 1 | 91.10 | 89.36 | 19.58 | 16.46 |
| full6 | tedious × 10 | 199.27 | 245.67 | 80.75 | 63.94 |

## Kế hoạch PostgreSQL

Các giá trị dưới đây đến từ phiên chẩn đoán riêng. `Con` là số hàng thực trả ở nút ngay dưới Limit. Đọc thêm bộ đệm hit/read, thời gian lập kế hoạch, kiểu bind và cây đầy đủ trong tệp từng cỡ. Thời gian một EXPLAIN ANALYZE không ước lượng p95 đầu cuối.

| Cỡ | Trang | Mã | Chế độ | Con | Sort | Khối tạm ghi | Khối hit/read | Thực thi ms |
|---|---|---|---|---:|---|---:|---|---:|
| [S](../evidence/g9/b33ee2c/g9.6/plan-96-S.json) | deep | R42 | generic | 100 | 0 | 0 | 26 / 0 | 0.358 |
| [S](../evidence/g9/b33ee2c/g9.6/plan-96-S.json) | deep | R42 | custom | 100 | 0 | 0 | 26 / 0 | 0.493 |
| [S](../evidence/g9/b33ee2c/g9.6/plan-96-S.json) | deep | O42 | generic | 1700 | 0 | 0 | 26 / 0 | 0.666 |
| [S](../evidence/g9/b33ee2c/g9.6/plan-96-S.json) | deep | O42 | custom | 1700 | 0 | 0 | 26 / 0 | 0.474 |
| [M](../evidence/g9/b33ee2c/g9.6/plan-96-M.json) | deep | R42 | generic | 100 | 0 | 0 | 214 / 0 | 6.270 |
| [M](../evidence/g9/b33ee2c/g9.6/plan-96-M.json) | deep | R42 | custom | 100 | 0 | 0 | 214 / 0 | 3.689 |
| [M](../evidence/g9/b33ee2c/g9.6/plan-96-M.json) | deep | O42 | generic | 15900 | 0 | 0 | 214 / 0 | 4.709 |
| [M](../evidence/g9/b33ee2c/g9.6/plan-96-M.json) | deep | O42 | custom | 15900 | 0 | 0 | 214 / 0 | 5.219 |
| [L](../evidence/g9/b33ee2c/g9.6/plan-96-L.json) | deep | R42 | generic | 100 | 0 | 0 | 2111 / 0 | 30.245 |
| [L](../evidence/g9/b33ee2c/g9.6/plan-96-L.json) | deep | R42 | custom | 100 | 0 | 0 | 2111 / 0 | 31.051 |
| [L](../evidence/g9/b33ee2c/g9.6/plan-96-L.json) | deep | O42 | generic | 159900 | 0 | 0 | 2111 / 0 | 42.092 |
| [L](../evidence/g9/b33ee2c/g9.6/plan-96-L.json) | deep | O42 | custom | 159900 | 0 | 0 | 2111 / 0 | 46.391 |
| [L](../evidence/g9/b33ee2c/g9.6/plan-96-L.json) | first | R42 | generic | 100 | 0 | 0 | 7 / 0 | 0.111 |
| [L](../evidence/g9/b33ee2c/g9.6/plan-96-L.json) | first | R42 | custom | 100 | 0 | 0 | 7 / 0 | 0.114 |
| [L](../evidence/g9/b33ee2c/g9.6/plan-96-L.json) | first | O42 | generic | 100 | 0 | 0 | 7 / 0 | 0.073 |
| [L](../evidence/g9/b33ee2c/g9.6/plan-96-L.json) | first | O42 | custom | 100 | 0 | 0 | 7 / 0 | 0.051 |
