//===--- Kosix.cpp - KosixOS ToolChain Implementations ----------*- C++ -*-===//
//
// Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
// See https://llvm.org/LICENSE.txt for license information.
// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//
//===----------------------------------------------------------------------===//

#include "Kosix.h"
#include "clang/Driver/CommonArgs.h"
#include "clang/Driver/Compilation.h"
#include "clang/Driver/Driver.h"
#include "clang/Options/Options.h"
#include "llvm/Option/ArgList.h"
#include "llvm/Support/Path.h"
#include "llvm/Support/VirtualFileSystem.h"

using namespace clang::driver;
using namespace clang::driver::toolchains;
using namespace clang;
using namespace llvm::opt;

static constexpr const char *GccTriple = "x86_64-kosix";

static std::string newestGccVersion(const Driver &D) {
  std::string Dir = D.SysRoot + "/usr/lib/gcc/" + GccTriple;
  std::error_code EC;
  Generic_GCC::GCCVersion Best = Generic_GCC::GCCVersion::Parse("0.0.0");
  std::string BestText;
  for (llvm::vfs::directory_iterator It = D.getVFS().dir_begin(Dir, EC), End;
       !EC && It != End; It = It.increment(EC)) {
    StringRef Name = llvm::sys::path::filename(It->path());
    Generic_GCC::GCCVersion Version = Generic_GCC::GCCVersion::Parse(Name);
    if (Version.Major > 0 && Version > Best) {
      Best = Version;
      BestText = Name.str();
    }
  }
  return BestText;
}

Kosix::Kosix(const Driver &D, const llvm::Triple &Triple, const ArgList &Args)
    : Generic_ELF(D, Triple, Args), GccVersion(newestGccVersion(D)) {
  if (!GccVersion.empty())
    getFilePaths().push_back(concat(D.SysRoot, "/usr/lib/gcc/") + GccTriple +
                             "/" + GccVersion);
  getFilePaths().push_back(concat(D.SysRoot, "/usr/lib"));
  getFilePaths().push_back(concat(D.SysRoot, "/lib"));
}

Tool *Kosix::buildLinker() const { return new tools::kosix::Linker(*this); }

void Kosix::AddClangSystemIncludeArgs(const ArgList &DriverArgs,
                                      ArgStringList &CC1Args) const {
  const Driver &D = getDriver();
  if (DriverArgs.hasArg(options::OPT_nostdinc))
    return;
  if (!DriverArgs.hasArg(options::OPT_nobuiltininc))
    addSystemInclude(DriverArgs, CC1Args, concat(D.ResourceDir, "/include"));
  if (DriverArgs.hasArg(options::OPT_nostdlibinc))
    return;
  addSystemInclude(DriverArgs, CC1Args, concat(D.SysRoot, "/usr/include"));
}

void Kosix::addLibStdCxxIncludePaths(const ArgList &DriverArgs,
                                     ArgStringList &CC1Args) const {
  if (GccVersion.empty())
    return;
  std::string Base = concat(getDriver().SysRoot, "/usr/include/c++/") + GccVersion;
  addSystemInclude(DriverArgs, CC1Args, Base);
  addSystemInclude(DriverArgs, CC1Args, Base + "/" + GccTriple);
  addSystemInclude(DriverArgs, CC1Args, Base + "/backward");
}

namespace {

struct LinkMode {
  bool Shared;
  bool Static;
  bool StaticPIE;
  bool PIE;
};

LinkMode linkMode(const ToolChain &TC, const ArgList &Args) {
  LinkMode Mode;
  Mode.Shared = Args.hasArg(options::OPT_shared);
  Mode.StaticPIE = Args.hasArg(options::OPT_static_pie);
  Mode.Static = Args.hasArg(options::OPT_static) && !Mode.StaticPIE;
  Arg *A = Args.getLastArg(options::OPT_pie, options::OPT_no_pie,
                           options::OPT_nopie);
  Mode.PIE = !Mode.Shared && !Mode.Static &&
             (Mode.StaticPIE ||
              (A ? A->getOption().matches(options::OPT_pie)
                 : TC.isPIEDefault(Args)));
  return Mode;
}

const char *startFile(const LinkMode &Mode) {
  if (Mode.StaticPIE)
    return "rcrt1.o";
  return Mode.PIE ? "Scrt1.o" : "crt1.o";
}

const char *crtBegin(const LinkMode &Mode) {
  if (Mode.Static)
    return "crtbeginT.o";
  return Mode.Shared || Mode.PIE ? "crtbeginS.o" : "crtbegin.o";
}

const char *crtEnd(const LinkMode &Mode) {
  return Mode.Shared || Mode.PIE ? "crtendS.o" : "crtend.o";
}

void addLinkModeArgs(const ToolChain &TC, const LinkMode &Mode,
                     const ArgList &Args, ArgStringList &CmdArgs) {
  if (Mode.Shared)
    CmdArgs.push_back("-shared");
  if (Mode.StaticPIE) {
    CmdArgs.append({"-static", "-pie", "--no-dynamic-linker", "-z", "text"});
    return;
  }
  if (Mode.Static) {
    CmdArgs.push_back("-static");
    return;
  }
  if (Args.hasArg(options::OPT_r))
    return;
  if (Args.hasArg(options::OPT_rdynamic))
    CmdArgs.push_back("-export-dynamic");
  if (Mode.Shared)
    return;
  if (Mode.PIE)
    CmdArgs.push_back("-pie");
  CmdArgs.push_back("-dynamic-linker");
  CmdArgs.push_back(Args.MakeArgString(static_cast<const toolchains::Kosix &>(TC).getDynamicLinker(Args)));
}

} // namespace

void tools::kosix::Linker::ConstructJob(Compilation &C, const JobAction &JA,
                                        const InputInfo &Output,
                                        const InputInfoList &Inputs,
                                        const ArgList &Args,
                                        const char *LinkingOutput) const {
  const auto &TC = static_cast<const Generic_ELF &>(getToolChain());
  const Driver &D = TC.getDriver();
  const LinkMode Mode = linkMode(TC, Args);
  ArgStringList CmdArgs;

  if (!D.SysRoot.empty())
    CmdArgs.push_back(Args.MakeArgString("--sysroot=" + D.SysRoot));
  addLinkModeArgs(TC, Mode, Args, CmdArgs);
  CmdArgs.push_back("--eh-frame-hdr");
  if (Output.isFilename()) {
    CmdArgs.push_back("-o");
    CmdArgs.push_back(Output.getFilename());
  }

  bool NoStdLib = Args.hasArg(options::OPT_nostdlib, options::OPT_r);
  bool NoDefaultLibs = NoStdLib || Args.hasArg(options::OPT_nodefaultlibs);
  bool StartFiles = !NoStdLib && !Args.hasArg(options::OPT_nostartfiles);
  bool LibC = !NoDefaultLibs && !Args.hasArg(options::OPT_nolibc);
  bool LibCxx = D.CCCIsCXX() && !NoDefaultLibs &&
                !Args.hasArg(options::OPT_nostdlibxx);

  if (StartFiles) {
    if (!Mode.Shared)
      CmdArgs.push_back(Args.MakeArgString(TC.GetFilePath(startFile(Mode))));
    CmdArgs.push_back(Args.MakeArgString(TC.GetFilePath("crti.o")));
    CmdArgs.push_back(Args.MakeArgString(TC.GetFilePath(crtBegin(Mode))));
  }

  Args.addAllArgs(CmdArgs, {options::OPT_L, options::OPT_u});
  TC.AddFilePathLibArgs(Args, CmdArgs);
  if (auto LTO = TC.getLTOMode(Args); LTO != LTOK_None)
    addLTOOptions(TC, Args, CmdArgs, Output, Inputs, LTO == LTOK_Thin);
  Args.addAllArgs(CmdArgs, {options::OPT_T_Group, options::OPT_s,
                            options::OPT_t, options::OPT_r});
  AddLinkerInputs(TC, Inputs, Args, CmdArgs, JA);

  if (LibCxx) {
    TC.AddCXXStdlibLibArgs(Args, CmdArgs);
    CmdArgs.push_back("-lm");
  }
  Args.ClaimAllArgs(options::OPT_stdlib_EQ);
  Args.ClaimAllArgs(options::OPT_pthread);
  Args.ClaimAllArgs(options::OPT_pthreads);

  if (!NoDefaultLibs) {
    if (Mode.Static || Mode.StaticPIE)
      CmdArgs.push_back("--start-group");
    AddRunTimeLibs(TC, D, CmdArgs, Args);
    if (LibC)
      CmdArgs.push_back("-lc");
    if (Mode.Static || Mode.StaticPIE)
      CmdArgs.push_back("--end-group");
    else
      AddRunTimeLibs(TC, D, CmdArgs, Args);
  }

  if (StartFiles) {
    CmdArgs.push_back(Args.MakeArgString(TC.GetFilePath(crtEnd(Mode))));
    CmdArgs.push_back(Args.MakeArgString(TC.GetFilePath("crtn.o")));
  }

  const char *Exec = Args.MakeArgString(TC.GetLinkerPath());
  C.addCommand(std::make_unique<Command>(JA, *this,
                                         ResponseFileSupport::AtFileCurCP(),
                                         Exec, CmdArgs, Inputs, Output));
}
