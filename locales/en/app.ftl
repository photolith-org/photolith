# SPDX-FileCopyrightText: 2026 Photolith contributors
# SPDX-License-Identifier: GPL-3.0-or-later

-app-name = Photolith

## Sizes of memory and files. $amount is a number, with at most one digit
## after the decimal point from kilobytes up.

size-bytes =
    { $amount ->
        [one] { $amount } byte
       *[other] { $amount } bytes
    }
size-kilobytes = { $amount } kB
size-megabytes = { $amount } MB
size-gigabytes = { $amount } GB

## Problems. Each says what happened and, where something can be done, what.
## $name is the name of a file as the system shows it.

error-unrecognized = “{ $name }” is not an image that { -app-name } can open.
error-damaged = “{ $name }” is damaged or incomplete and cannot be opened.
error-unreadable = “{ $name }” could not be read. Check that the file still exists and that you may open it.
# $needed and $limit are sizes of memory.
error-too-large = “{ $name }” needs { $needed } of memory and { $limit } is available to { -app-name }. Close other documents and try again.
# $needed is a size of memory.
error-out-of-memory = The system could not provide { $needed } of memory. Close other documents or applications and try again.
# $log is the location of a file.
error-defect = { -app-name } ran into a problem it did not expect. The details are in the log at { $log }.
