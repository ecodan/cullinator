"""Central logging for the explainer scripts: one logger name, stdout plus an optional rotating file."""
import logging
import logging.handlers
import sys
from pathlib import Path

LOG_FORMAT: str = "%(asctime)s [%(levelname)s] <%(filename)s:%(lineno)s> %(message)s"
LOGGER_NAME: str = "explainer"


def create_logger(name: str = LOGGER_NAME, log_file: Path | None = None) -> logging.Logger:
    """Create the logger once; later calls with the same name return it unchanged."""
    logger: logging.Logger = logging.getLogger(name)
    if logger.handlers:
        return logger
    logger.setLevel(logging.INFO)
    formatter: logging.Formatter = logging.Formatter(LOG_FORMAT)
    stdout: logging.Handler = logging.StreamHandler(sys.stdout)
    stdout.setFormatter(formatter)
    logger.addHandler(stdout)
    if log_file is not None:
        log_file.parent.mkdir(parents=True, exist_ok=True)
        rotating: logging.Handler = logging.handlers.RotatingFileHandler(log_file, maxBytes=1_000_000, backupCount=2)
        rotating.setFormatter(formatter)
        logger.addHandler(rotating)
    return logger
