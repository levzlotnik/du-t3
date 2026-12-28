-- Native Neovim 0.11+ LSP config for `du-t3` (`cargo-du-t3 lsp`).
-- Runs alongside `rust_analyzer` and attaches per-crate to Cargo packages using `du-t3`.

---@param path string
---@return string|nil
local function read_file(path)
    local f = io.open(path, "r")
    if not f then
        return nil
    end
    local content = f:read("*a")
    f:close()
    return content
end

---@type vim.lsp.Config
return {
    cmd = { "cargo-du-t3", "lsp" },
    filetypes = { "rust" },
    root_dir = function(bufnr, on_dir)
        local fname = vim.api.nvim_buf_get_name(bufnr)
        if fname == "" then
            return
        end

        for dir in vim.fs.parents(fname) do
            local content = read_file(dir .. "/Cargo.toml")
            if content and ("\n" .. content):match("\n%s*%[package%]") then
                if content:find("du%-t3") and not content:match('name%s*=%s*"cargo%-du%-t3"') then
                    on_dir(dir)
                end
                return
            end
        end
    end,
}
