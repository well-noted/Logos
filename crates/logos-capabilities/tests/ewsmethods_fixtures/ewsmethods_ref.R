# Writes the files in this folder from the R package EWSmethods (MIT license, copyright "EWSmethods
# authors"; https://github.com/duncanobrien/EWSmethods, version 1.3.4), run
# as a black box on its bundled example data simTransComms (O'Brien et al. 2022, Figs 4 to 7):
# the first community, species 3 for the univariate indicators and species 1 to 5 for the
# multivariate ones, up to the tipping point.
#
#   Rscript ewsmethods_ref.R <output folder>
suppressMessages(library(EWSmethods))
out <- commandArgs(trailingOnly = TRUE)[1]
data(simTransComms)
d <- simTransComms[[1]]
pre <- subset(d, time < inflection_pt)
write.csv(pre[, c("time", paste0("spp_", 1:5))], file.path(out, "data.csv"), row.names = FALSE)
mets <- c("ar1", "SD", "cv", "skew", "kurt", "rr", "dr")
u <- uniEWS(data = pre[, c("time", "spp_3")], metrics = mets, method = "rolling", winsize = 50)
write.csv(u$EWS$raw[, c("time", mets)], file.path(out, "uni_roll_raw.csv"), row.names = FALSE)
write.csv(u$EWS$cor, file.path(out, "uni_roll_tau.csv"), row.names = FALSE)
e <- uniEWS(data = pre[, c("time", "spp_3")], metrics = mets, method = "expanding", burn_in = 50, threshold = 2)
keep <- c("ar1", "SD", "cv", "skew", "kurt", "SD + ar1", "ar1 + cv + kurt + skew")
write.csv(e$EWS[e$EWS$metric.code %in% keep, c("time", "metric.code", "str", "threshold.crossed")],
          file.path(out, "uni_exp.csv"), row.names = FALSE)
m <- multiEWS(data = pre[, c("time", paste0("spp_", 1:5))], method = "rolling", winsize = 50)
write.csv(m$EWS$raw, file.path(out, "multi_roll_raw.csv"), row.names = FALSE)
write.csv(m$EWS$cor, file.path(out, "multi_roll_tau.csv"), row.names = FALSE)
mx <- multiEWS(data = pre[, c("time", paste0("spp_", 1:5))], method = "expanding", burn_in = 50, threshold = 2)
write.csv(mx$EWS$raw[, c("time", "metric.code", "str", "threshold.crossed")], file.path(out, "multi_exp.csv"), row.names = FALSE)
cat("written\n")
