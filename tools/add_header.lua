#!/usr/bin/env lua

local MARKER = "SPDK-License-Identifier:"

local function current_year()
	return os.date("%Y")
end

local function make_header(filename, author, year, license_id)
	return string.format(
		[[/*
  *File: %s 
  * Author: %s 
  * Year: %s 
  * SPDK-License-Identifier: %s 
  */
  ]],
		filename,
		author,
		year,
		license_id
	)
end

local function read_file(path)
	local f, err = io.open(path, "rb")
	if not f then
		return nil, err
	end
	local content = f:read("*a")
	f:close()
	return content
end

local function write_file(path, content)
	local f, err = io.open(path, "wb")
	if not f then
		return nil, err
	end
	f:write(content)
	f:close()
	return true
end

local function basename(path)
	return path:match("([^/\\]+)$") or path
end

local function print_usage()
	print([[
Usage: add_header.lua --author "Name" [--license "GPL-3.0-or-later"] [--year YYYY] [--dry-run] <files...>
]])
end

local author = nil
local license_id = "GPL-3.0-or-later"
local year = current_year()
local dry_run = false
local files = {}

local i = 1
while i <= #arg do
	local a = arg[i]
	if a == "--author" and arg[i + 1] then
		author = arg[i + 1]
		i = i + 2
	elseif a == "--license" and arg[i + 1] then
		license_id = arg[i + 1]
		i = i + 2
	elseif a == "--year" and arg[i + 1] then
		year = arg[i + 1]
		i = i + 2
	elseif a == "--dry-run" then
		dry_run = true
		i = i + 1
	elseif a == "--help" or a == "-h" then
		print_usage()
		os.exit(0)
	elseif a:sub(1, 1) == "-" then
		io.stderr:write("Unknown option: " .. a .. "\n")
		print_usage()
		os.exit(1)
	else
		table.insert(files, a)
		i = i + 1
	end
end

if not author or #files == 0 then
	io.stderr:write("Error: --author and at least one file are required.\n")
	print_usage()
	os.exit(1)
end

for _, path in ipairs(files) do
	local content, err = read_file(path)
	if not content then
		io.stderr:write(string.format("skip (cannot read %s): %s\n", path, tostring(err)))
	elseif content:find(MARKER, 1, true) then
		print(string.format("skip (already has header): %s", path))
	else
		local header = make_header(basename(path), author, year, license_id)
		local updated = header .. content
		if dry_run then
			print(string.format("would update: %s", path))
		else
			local ok, werr = write_file(path, updated)
			if ok then
				print(string.format("updated: %s", path))
			else
				io.stderr:write(string.format("error writing %s: %s\n", path, tostring(werr)))
			end
		end
	end
end
